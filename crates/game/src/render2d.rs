//! Top-down 2D tactical view.
use crate::input::{CursorSet, CursorWorld, DragState, ScriptCursor};
use crate::state::*;
use crate::terrain_tex::terrain_image;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use bevy_egui::input::EguiWantsInput;
use sim_core::*;

pub struct Render2dPlugin;

#[derive(Component)]
pub struct View2d;
#[derive(Component)]
struct SoldierSprite(usize);
#[derive(Component)]
struct WeaponSprite(usize);
#[derive(Component)]
struct ProjSprite(usize);
#[derive(Component)]
struct UnitLabel(UnitId);
#[derive(Component)]
struct Smoke2d {
    age: f32,
    life: f32,
}

/// Map texture (also used by the minimap).
#[derive(Resource, Clone)]
pub struct MapTexture(pub Handle<Image>);

#[derive(Resource, Default)]
struct Scene2d {
    spawned: bool,
    proj_pool: usize,
}

#[derive(Resource)]
pub struct Cam2d {
    pub center: Vec2,
    pub scale: f32,
}

impl Plugin for Render2dPlugin {
    fn build(&self, app: &mut App) {
        let in_2d = in_state(AppState::Battle).and_then(in_state(ViewMode::TwoD));
        app.init_resource::<Scene2d>()
            .insert_resource(Cam2d { center: Vec2::new(500.0, 200.0), scale: 0.5 })
            .add_systems(OnEnter(AppState::Battle), (create_map_texture, init_camera_focus))
            .add_systems(OnExit(ViewMode::TwoD), despawn_2d)
            .add_systems(OnExit(AppState::Battle), despawn_2d)
            .add_systems(Update, spawn_scene.run_if(in_2d.clone()))
            .add_systems(Update, (camera_2d, cursor_2d).chain().in_set(CursorSet).run_if(in_2d.clone()))
            .add_systems(
                Update,
                (sync_soldiers, sync_projectiles, sync_labels, smoke_2d, gizmos_2d)
                    .after(crate::bridge::SimSet)
                    .run_if(in_2d),
            );
    }
}

fn create_map_texture(mut commands: Commands, br: Res<BattleRes>, mut images: ResMut<Assets<Image>>) {
    let img = terrain_image(&br.battle.terrain, 2.0, true);
    commands.insert_resource(MapTexture(images.add(img)));
}

fn init_camera_focus(br: Res<BattleRes>, mut cam: ResMut<Cam2d>, mut rig: ResMut<crate::render3d::CamRig>) {
    let (a, b) = br.battle.map().deploy_zone(br.player);
    let c = (a + b) * 0.5 + if br.player == 0 { Vec2::Y * 80.0 } else { -Vec2::Y * 80.0 };
    cam.center = c;
    cam.scale = 0.45;
    rig.focus = c;
    rig.yaw = if br.player == 0 { 0.0 } else { std::f32::consts::PI };
    rig.pitch = 0.75;
    rig.dist = 220.0;
}

fn despawn_2d(mut commands: Commands, q: Query<Entity, With<View2d>>, mut scene: ResMut<Scene2d>) {
    for e in &q {
        commands.entity(e).despawn();
    }
    scene.spawned = false;
    scene.proj_pool = 0;
}

fn soldier_color(br: &BattleRes, unit: &Unit, def: &UnitDef, general: bool) -> Color {
    let base = br.side_color(unit.side).to_srgba();
    let mut c = Vec3::new(base.red, base.green, base.blue);
    if def.class.is_cavalry() {
        c *= 0.75;
    } else if def.class.is_missile() {
        c = c.lerp(Vec3::splat(1.0), 0.25);
    }
    if general {
        c = Vec3::new(1.0, 0.85, 0.2);
    }
    Color::srgb(c.x, c.y, c.z)
}

fn spawn_scene(mut commands: Commands, mut scene: ResMut<Scene2d>, br: Res<BattleRes>, map: Option<Res<MapTexture>>, cam: Res<Cam2d>) {
    if scene.spawned {
        return;
    }
    let Some(map) = map else { return };
    scene.spawned = true;
    let t = &br.battle.terrain;
    commands.spawn((
        Camera2d,
        MainCam,
        View2d,
        DespawnOnExit(AppState::Battle),
        Projection::Orthographic(OrthographicProjection { scale: cam.scale, ..OrthographicProjection::default_2d() }),
        Transform::from_xyz(cam.center.x, cam.center.y, 100.0),
    ));
    commands.spawn((
        Sprite { image: map.0.clone(), custom_size: Some(Vec2::new(t.width(), t.depth())), ..default() },
        Transform::from_xyz(t.width() * 0.5, t.depth() * 0.5, 0.0),
        View2d,
        DespawnOnExit(AppState::Battle),
    ));
    for (i, s) in br.battle.soldiers.iter().enumerate() {
        let unit = &br.battle.units[s.unit as usize];
        let def = &br.battle.defs.defs[unit.def];
        let size = if def.class.is_cavalry() { Vec2::new(0.9, 2.2) } else { Vec2::new(0.62, 0.42) };
        commands.spawn((
            Sprite { color: soldier_color(&br, unit, def, s.is_general), custom_size: Some(size), ..default() },
            Transform::from_xyz(s.pos.x, s.pos.y, 2.0),
            SoldierSprite(i),
            View2d,
            DespawnOnExit(AppState::Battle),
        ));
        let weapon = match def.class {
            UnitClass::SpearInfantry | UnitClass::Cavalry => Some(Vec2::new(0.07, 3.0)),
            UnitClass::PolearmInfantry => Some(Vec2::new(0.08, 2.0)),
            _ => None,
        };
        if let Some(w) = weapon {
            commands.spawn((
                Sprite { color: Color::srgb(0.25, 0.2, 0.15), custom_size: Some(w), ..default() },
                Transform::from_xyz(s.pos.x, s.pos.y, 2.1),
                WeaponSprite(i),
                View2d,
                DespawnOnExit(AppState::Battle),
            ));
        }
    }
    for u in &br.battle.units {
        commands.spawn((
            Text2d::new(""),
            TextFont { font_size: FontSize::Px(22.0), ..default() },
            TextColor(Color::WHITE),
            Transform::from_xyz(u.centroid.x, u.centroid.y, 50.0),
            UnitLabel(u.id),
            View2d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}

fn camera_2d(
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    time: Res<Time>,
    egui: Res<EguiWantsInput>,
    br: Res<BattleRes>,
    mut cam: ResMut<Cam2d>,
    mut q: Query<(&mut Transform, &mut Projection), With<MainCam>>,
) {
    let dt = time.delta_secs();
    let mut pan = Vec2::ZERO;
    if !egui.wants_any_keyboard_input() {
        if keys.pressed(KeyCode::KeyW) || keys.pressed(KeyCode::ArrowUp) { pan.y += 1.0; }
        if keys.pressed(KeyCode::KeyS) || keys.pressed(KeyCode::ArrowDown) { pan.y -= 1.0; }
        if keys.pressed(KeyCode::KeyA) || keys.pressed(KeyCode::ArrowLeft) { pan.x -= 1.0; }
        if keys.pressed(KeyCode::KeyD) || keys.pressed(KeyCode::ArrowRight) { pan.x += 1.0; }
    }
    let s = cam.scale;
    cam.center += pan * 900.0 * s * dt;
    if mouse.pressed(MouseButton::Middle) {
        cam.center += Vec2::new(-motion.delta.x, motion.delta.y) * s;
    }
    if !egui.wants_any_pointer_input() && scroll.delta.y != 0.0 {
        cam.scale = (cam.scale * (1.0 - scroll.delta.y.clamp(-5.0, 5.0) * 0.1)).clamp(0.04, 2.5);
    }
    let t = &br.battle.terrain;
    cam.center = cam.center.clamp(Vec2::ZERO, Vec2::new(t.width(), t.depth()));
    for (mut tf, mut proj) in &mut q {
        tf.translation.x = cam.center.x;
        tf.translation.y = cam.center.y;
        if let Projection::Orthographic(o) = &mut *proj {
            o.scale = cam.scale;
        }
    }
}

fn cursor_2d(
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    script: Res<ScriptCursor>,
    mut cursor: ResMut<CursorWorld>,
) {
    cursor.pos = None;
    cursor.screen = None;
    let Ok(win) = windows.single() else { return };
    let Some(sp) = script.screen(win) else { return };
    cursor.screen = Some(sp);
    if let Ok((cam, gt)) = cams.single() {
        cursor.pos = cam.viewport_to_world_2d(gt, sp).ok();
    }
}

fn sync_soldiers(
    br: Res<BattleRes>,
    mut q: Query<(&SoldierSprite, &mut Transform, &mut Sprite, &mut Visibility), Without<WeaponSprite>>,
    mut wq: Query<(&WeaponSprite, &mut Transform, &mut Visibility), Without<SoldierSprite>>,
) {
    let b = &br.battle;
    let t = b.time_s();
    for (SoldierSprite(i), mut tf, mut sprite, mut vis) in &mut q {
        let s = &b.soldiers[*i];
        let unit = &b.units[s.unit as usize];
        let def = &b.defs.defs[unit.def];
        if s.state == SoldierState::Escaped || (s.alive() && !br.unit_visible(s.unit)) {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        let mut pos = br.soldier_pos(*i);
        let angle = s.facing.y.atan2(s.facing.x) - std::f32::consts::FRAC_PI_2;
        let mut color = soldier_color(&br, unit, def, s.is_general);
        if s.alive() {
            let lunge = if s.attack_anim > 0.0 { (s.attack_anim / 0.45 * std::f32::consts::PI).sin() * 0.35 } else { 0.0 };
            pos += s.facing * lunge;
            tf.translation = pos.extend(2.0);
            if br.selection.contains(&s.unit) {
                color = color.mix(&Color::WHITE, 0.4);
            } else if br.hovered == Some(s.unit) {
                color = color.mix(&Color::WHITE, 0.2);
            }
            if unit.is_routing() && (t * 4.0).sin() > 0.0 {
                color = color.mix(&Color::srgb(1.0, 1.0, 1.0), 0.5);
            }
            if s.fire_anim > 0.4 {
                color = color.mix(&Color::srgb(1.0, 0.9, 0.5), 0.6);
            }
        } else {
            tf.translation = pos.extend(1.0);
            color = color.mix(&Color::srgb(0.2, 0.15, 0.1), 0.65);
        }
        tf.rotation = Quat::from_rotation_z(angle);
        sprite.color = color;
    }
    for (WeaponSprite(i), mut tf, mut vis) in &mut wq {
        let s = &b.soldiers[*i];
        if !s.alive() || !br.unit_visible(s.unit) {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        let pos = br.soldier_pos(*i);
        let right = sim_core::math::right_of(s.facing);
        let thrust = if s.attack_anim > 0.0 { (s.attack_anim / 0.45 * std::f32::consts::PI).sin() * 0.6 } else { 0.0 };
        let p = pos + right * 0.22 + s.facing * (0.9 + thrust);
        tf.translation = p.extend(2.1);
        tf.rotation = Quat::from_rotation_z(s.facing.y.atan2(s.facing.x) - std::f32::consts::FRAC_PI_2);
    }
}

fn sync_projectiles(
    mut commands: Commands,
    br: Res<BattleRes>,
    mut scene: ResMut<Scene2d>,
    mut q: Query<(&ProjSprite, &mut Transform, &mut Sprite, &mut Visibility)>,
) {
    let projs = &br.battle.projectiles;
    while scene.proj_pool < projs.len() {
        commands.spawn((
            Sprite { color: Color::WHITE, custom_size: Some(Vec2::new(0.08, 1.0)), ..default() },
            Transform::from_xyz(0.0, 0.0, 5.0),
            Visibility::Hidden,
            ProjSprite(scene.proj_pool),
            View2d,
            DespawnOnExit(AppState::Battle),
        ));
        scene.proj_pool += 1;
    }
    let t = &br.battle.terrain;
    for (ProjSprite(i), mut tf, mut sprite, mut vis) in &mut q {
        let Some(p) = projs.get(*i) else {
            *vis = Visibility::Hidden;
            continue;
        };
        *vis = Visibility::Inherited;
        let ground = t.height_at(p.pos.truncate());
        let lift = (p.pos.z - ground).max(0.0) * 0.5;
        tf.translation = Vec3::new(p.pos.x, p.pos.y + lift, 5.0);
        let v = p.vel.truncate();
        tf.rotation = Quat::from_rotation_z(v.y.atan2(v.x) - std::f32::consts::FRAC_PI_2);
        match p.kind {
            MissileKind::Arrow => {
                sprite.custom_size = Some(Vec2::new(0.1, 1.1));
                sprite.color = Color::srgb(0.95, 0.92, 0.8);
            }
            MissileKind::Bullet => {
                sprite.custom_size = Some(Vec2::new(0.25, 2.5));
                sprite.color = Color::srgb(1.0, 0.85, 0.3);
            }
        }
    }
}

fn sync_labels(br: Res<BattleRes>, cam: Res<Cam2d>, mut q: Query<(&UnitLabel, &mut Text2d, &mut TextColor, &mut Transform, &mut Visibility)>) {
    let b = &br.battle;
    for (UnitLabel(id), mut text, mut color, mut tf, mut vis) in &mut q {
        let u = &b.units[*id as usize];
        if u.alive == 0 || !br.unit_visible(*id) {
            *vis = Visibility::Hidden;
            continue;
        }
        *vis = Visibility::Inherited;
        let def = &b.defs.defs[u.def];
        let label = format!("{} {}", class_abbrev(def.class), u.alive);
        if text.0 != label {
            text.0 = label;
        }
        let mut c = morale_color(u.morale_state);
        if u.side != br.player {
            c = c.mix(&Color::srgb(1.0, 0.6, 0.6), 0.5);
        }
        color.0 = c;
        let up = if br.player == 0 { 1.0 } else { 1.0 };
        tf.translation = Vec3::new(u.centroid.x, u.centroid.y + (u.radius + 3.0) * up + 6.0 * cam.scale, 50.0);
        tf.scale = Vec3::splat((cam.scale * 0.7).max(0.06));
    }
}

fn smoke_2d(mut commands: Commands, time: Res<Time>, br: Res<BattleRes>, mut q: Query<(Entity, &mut Smoke2d, &mut Sprite, &mut Transform)>) {
    for e in &br.frame_events {
        if let BattleEvent::Fired { kind: MissileKind::Bullet, unit, .. } = e {
            if !br.unit_visible(*unit) {
                continue;
            }
            let u = &br.battle.units[*unit as usize];
            let n = 4.min(u.alive as usize);
            for k in 0..n {
                let off = Vec2::new(((k * 37) % 11) as f32 - 5.0, ((k * 53) % 7) as f32 - 3.0) * (u.radius / 6.0);
                let p = u.anchor + u.facing * 2.0 + off;
                commands.spawn((
                    Sprite { color: Color::srgba(0.85, 0.85, 0.85, 0.5), custom_size: Some(Vec2::splat(3.0)), ..default() },
                    Transform::from_xyz(p.x, p.y, 6.0),
                    Smoke2d { age: 0.0, life: 5.0 },
                    View2d,
                    DespawnOnExit(AppState::Battle),
                ));
            }
        }
    }
    let dt = time.delta_secs() * if br.paused { 0.0 } else { br.speed };
    for (e, mut s, mut sprite, mut tf) in &mut q {
        s.age += dt;
        if s.age >= s.life {
            commands.entity(e).despawn();
            continue;
        }
        let f = s.age / s.life;
        tf.scale = Vec3::splat(1.0 + f * 4.0);
        tf.translation += Vec3::new(0.6, 0.3, 0.0) * dt;
        sprite.color = Color::srgba(0.85, 0.85, 0.85, 0.5 * (1.0 - f));
    }
}

fn unit_rect(b: &Battle, u: &Unit) -> (Vec2, Vec2, f32) {
    let def = &b.defs.defs[u.def];
    let w = u.files.min(u.alive.max(1)) as f32 * def.spacing_x + 1.0;
    let depth = formation_depth(u.files, u.alive, def) + 1.5;
    let angle = u.facing.y.atan2(u.facing.x) - std::f32::consts::FRAC_PI_2;
    let c = if u.marching || u.cohesion_err < 3.0 && !u.engage { u.anchor - u.facing * (depth - 1.5) * 0.5 } else { u.centroid };
    (c, Vec2::new(w, depth), angle)
}

fn gizmos_2d(mut g: Gizmos, br: Res<BattleRes>, drag: Res<DragState>) {
    let b = &br.battle;
    let rot = |a: f32| Rot2::radians(a);
    if b.phase == Phase::Deployment {
        let (min, max) = b.map().deploy_zone(br.player);
        g.rect_2d(Isometry2d::from_translation((min + max) * 0.5), max - min, Color::srgba(1.0, 1.0, 0.4, 0.8));
    }
    // Last known positions of hidden enemies.
    for u in b.units.iter().filter(|u| u.side != br.player && u.alive > 0) {
        if !br.unit_visible(u.id) {
            if let Some(p) = b.last_seen[br.player as usize][u.id as usize] {
                g.circle_2d(Isometry2d::from_translation(p), 6.0, Color::srgba(1.0, 0.3, 0.3, 0.35));
            }
        }
    }
    if let Some(h) = br.hovered {
        let u = &b.units[h as usize];
        let (c, size, a) = unit_rect(b, u);
        let col = if u.side == br.player { Color::srgba(1.0, 1.0, 1.0, 0.6) } else { Color::srgba(1.0, 0.3, 0.2, 0.8) };
        g.rect_2d(Isometry2d::new(c, rot(a)), size, col);
    }
    for &id in &br.selection {
        let u = &b.units[id as usize];
        if u.alive == 0 {
            continue;
        }
        let (c, size, a) = unit_rect(b, u);
        g.rect_2d(Isometry2d::new(c, rot(a)), size, Color::srgb(1.0, 0.9, 0.3));
        match &u.order {
            Order::Move { dest, facing, .. } => {
                let def = &b.defs.defs[u.def];
                let depth = formation_depth(u.files, u.alive, def);
                let w = u.files as f32 * def.spacing_x;
                let fa = facing.y.atan2(facing.x) - std::f32::consts::FRAC_PI_2;
                let dc = *dest - *facing * depth * 0.5;
                let mut prev = u.centroid;
                for &p in &u.path {
                    g.line_2d(prev, p, Color::srgba(0.4, 1.0, 0.4, 0.6));
                    prev = p;
                }
                g.rect_2d(Isometry2d::new(dc, rot(fa)), Vec2::new(w, depth.max(1.0)), Color::srgba(0.4, 1.0, 0.4, 0.6));
                g.line_2d(*dest, *dest + *facing * 6.0, Color::srgba(0.4, 1.0, 0.4, 0.8));
            }
            Order::Attack { target, .. } => {
                let t = &b.units[*target as usize];
                g.line_2d(u.centroid, t.centroid, Color::srgba(1.0, 0.25, 0.2, 0.8));
                g.circle_2d(Isometry2d::from_translation(t.centroid), t.radius + 2.0, Color::srgba(1.0, 0.25, 0.2, 0.8));
            }
            _ => {}
        }
        if let Some(mt) = u.missile_target {
            let t = &b.units[mt as usize];
            g.line_2d(u.centroid, t.centroid, Color::srgba(1.0, 0.8, 0.2, 0.4));
        }
    }
    for p in &drag.preview {
        let u = &b.units[p.unit as usize];
        let def = &b.defs.defs[u.def];
        let depth = formation_depth(p.files, u.alive, def);
        let w = p.files as f32 * def.spacing_x;
        let a = p.facing.y.atan2(p.facing.x) - std::f32::consts::FRAC_PI_2;
        g.rect_2d(Isometry2d::new(p.dest - p.facing * depth * 0.5, rot(a)), Vec2::new(w, depth.max(1.0)), Color::srgba(1.0, 1.0, 1.0, 0.8));
        g.line_2d(p.dest, p.dest + p.facing * 6.0, Color::WHITE);
    }
}
