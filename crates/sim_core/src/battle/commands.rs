//! Checks, logs and carries out what commanders order.
use super::{Battle, BattleEvent, Phase};
use crate::army::*;
use crate::defs::DefLibrary;
use crate::math::*;
use crate::orders::*;

impl Battle {
    /// Submit a command from `side`. During deployment it applies immediately;
    /// during battle it applies at the start of the next tick.
    pub fn issue(&mut self, side: u8, cmd: Command) -> Result<(), CommandError> {
        if self.phase == Phase::Ended {
            return Err(CommandError::WrongPhase);
        }
        if let Some(uid) = cmd.unit() {
            let u = self.units.get(uid as usize).ok_or(CommandError::NoSuchUnit)?;
            if u.side != side {
                return Err(CommandError::NotYourUnit);
            }
            if !u.is_active() {
                return Err(CommandError::UnitCannotObey);
            }
        }
        if matches!(&cmd, Command::Queue(next) if !matches!(**next, Command::Move { .. } | Command::Attack { .. } | Command::Assault { .. }))
        {
            return Err(CommandError::CannotQueue);
        }
        if let Command::Attack { target, .. } = *cmd.order() {
            let t = self.units.get(target as usize).ok_or(CommandError::BadTarget)?;
            if t.side == side || t.alive == 0 {
                return Err(CommandError::BadTarget);
            }
        }
        if let Command::Assault { unit, piece, .. } = *cmd.order() {
            if !self.can_assault(unit, piece) {
                return Err(CommandError::BadTarget);
            }
        }
        if self.phase == Phase::Deployment {
            match cmd.clone() {
                Command::Deploy { unit, pos, facing, files } | Command::Move { unit, dest: pos, facing: Some(facing), files, .. } => {
                    if !self.in_deploy_zone(side, pos) {
                        return Err(CommandError::OutsideDeployment);
                    }
                    if let Some(f) = files {
                        let u = &mut self.units[unit as usize];
                        u.files = f.clamp(1, u.alive.max(1));
                    }
                    self.place_unit(unit, pos, facing);
                }
                Command::Move { unit, dest, facing: None, files, run } => {
                    let f = self.units[unit as usize].facing;
                    return self.issue(side, Command::Move { unit, dest, facing: Some(f), files, run });
                }
                Command::StartBattle => {
                    self.phase = Phase::Battle;
                }
                Command::FireAtWill { unit, on } => self.units[unit as usize].fire_at_will = on,
                Command::SetRun { unit, run } => self.units[unit as usize].run = run,
                // For when the battle has begun.
                Command::Queue(next) => self.queue(*next),
                _ => return Err(CommandError::WrongPhase),
            }
            self.log.push(LoggedCommand { tick: self.tick, side, cmd });
            self.update_unit_caches();
            return Ok(());
        }
        if matches!(cmd, Command::Deploy { .. } | Command::StartBattle) {
            return Err(CommandError::WrongPhase);
        }
        self.log.push(LoggedCommand { tick: self.tick, side, cmd: cmd.clone() });
        self.pending.push((side, cmd));
        Ok(())
    }

    /// Replace unit stats mid-battle (hot reload) and log it, so that a replay
    /// makes the same change at the same point. Returns the types updated.
    pub fn reload_stats(&mut self, units_ron: &str) -> Result<usize, String> {
        let lib = DefLibrary::from_ron(units_ron)?;
        let n = self.defs.hot_reload_from(&lib);
        self.stat_reloads.push(StatReload { tick: self.tick, after_commands: self.log.len(), units_ron: units_ron.to_string() });
        Ok(n)
    }

    pub(super) fn apply_command(&mut self, side: u8, cmd: Command) {
        let Some(uid) = cmd.unit() else { return };
        let ui = uid as usize;
        if self.units[ui].side != side || !self.units[ui].is_active() {
            return;
        }
        match cmd {
            Command::Queue(next) => return self.queue(*next),
            Command::Move { .. } | Command::Attack { .. } | Command::Assault { .. } | Command::Halt { .. } => self.units[ui].queue.clear(),
            _ => {}
        }
        self.obey(side, ui, cmd);
    }

    fn queue(&mut self, next: Command) {
        if let Some(unit) = next.unit() {
            self.units[unit as usize].queue.push(next);
        }
    }

    /// Goes on to what the unit was told to do after its last order.
    pub(crate) fn next_order(&mut self, ui: usize) {
        let next = self.units[ui].queue.remove(0);
        self.obey(self.units[ui].side, ui, next);
    }

    /// The moves and attacks before a unit: the one it is carrying out and those
    /// queued, with orders counted that wait for the next tick.
    pub fn plan_of(&self, unit: UnitId) -> Vec<Command> {
        let u = &self.units[unit as usize];
        let now = match u.order {
            Order::Move { dest, facing, run } => Some(Command::Move { unit, dest, facing: Some(facing), files: Some(u.files), run }),
            Order::Attack { target, run } => Some(Command::Attack { unit, target, run }),
            Order::Assault { piece, run } => Some(Command::Assault { unit, piece, run }),
            Order::Idle | Order::Flee => None,
        };
        let mut plan: Vec<Command> = now.into_iter().chain(u.queue.iter().cloned()).collect();
        for (_, cmd) in self.pending.iter().filter(|(side, cmd)| *side == u.side && cmd.unit() == Some(unit)) {
            match cmd {
                Command::Queue(next) => plan.push((**next).clone()),
                Command::Move { .. } | Command::Attack { .. } | Command::Assault { .. } => plan = vec![cmd.clone()],
                Command::Halt { .. } => plan.clear(),
                _ => {}
            }
        }
        plan
    }

    pub(crate) fn obey(&mut self, side: u8, ui: usize, cmd: Command) {
        match cmd {
            Command::Move { dest, facing, files, run, .. } => {
                let dest = self.terrain.nearest_passable(dest);
                let u = &mut self.units[ui];
                if let Some(f) = files {
                    u.files = f.clamp(1, u.alive.max(1));
                }
                let facing = facing.map(|f| safe_norm(f, u.facing)).unwrap_or_else(|| safe_norm(dest - u.centroid, u.facing));
                u.order = Order::Move { dest, facing, run };
                u.run = run;
                u.engage = false;
                if !self.defs.defs[u.def].class.is_missile() {
                    u.missile_target = None;
                }
                self.plan_move(ui);
            }
            Command::Attack { target, run, .. } => {
                let t = &self.units[target as usize];
                if t.side == side || t.alive == 0 {
                    return;
                }
                let u = &mut self.units[ui];
                u.order = Order::Attack { target, run };
                u.run = run;
                u.repath_timer = 0.0;
                if self.defs.defs[u.def].missile.is_some() {
                    u.missile_target = Some(target);
                }
            }
            Command::Assault { piece, run, .. } => self.order_assault(ui, piece, run),
            Command::Halt { .. } => self.halt(ui),
            Command::SetRun { run, .. } => {
                let u = &mut self.units[ui];
                u.run = run;
                match &mut u.order {
                    Order::Move { run: r, .. } | Order::Attack { run: r, .. } | Order::Assault { run: r, .. } => *r = run,
                    _ => {}
                }
                for next in &mut u.queue {
                    if let Command::Move { run: r, .. } | Command::Attack { run: r, .. } | Command::Assault { run: r, .. } = next {
                        *r = run;
                    }
                }
            }
            Command::FireAtWill { on, .. } => {
                let u = &mut self.units[ui];
                u.fire_at_will = on;
                if !on && !matches!(u.order, Order::Attack { .. }) {
                    u.missile_target = None;
                }
            }
            Command::Rally { .. } => {
                let u = &self.units[ui];
                if !u.is_general || u.rally_cooldown > 0.0 {
                    return;
                }
                let c = u.centroid;
                for v in self.units.iter_mut() {
                    if v.side == side && v.centroid.distance(c) < 90.0 && v.morale_state != MoraleState::Shattered {
                        v.rally_boost = 25.0;
                        v.shock *= 0.3;
                    }
                }
                self.units[ui].rally_cooldown = 90.0;
                self.events.push(BattleEvent::RallyCry { unit: ui as UnitId });
            }
            Command::Deploy { .. } | Command::StartBattle | Command::Queue(_) => {}
        }
    }
}
