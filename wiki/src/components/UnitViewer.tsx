import Box from '@mui/material/Box';
import Button from '@mui/material/Button';
import ToggleButton from '@mui/material/ToggleButton';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';
import Typography from '@mui/material/Typography';
import useMediaQuery from '@mui/material/useMediaQuery';
import { useEffect, useRef, useState } from 'react';
import { movesOf, UNIT_MODELS } from '../game/models';
import { isCavalry, type Unit } from '../game/units';
import type { Stage } from '../three/stage';
import { UnitPicture } from './UnitPicture';

type State = 'picture' | 'loading' | 'ready' | 'failed';

/** The unit's picture, which turns into a model to look at from all sides. */
export function UnitViewer({ unit }: { unit: Unit }) {
  const [state, setState] = useState<State>('picture');
  const [move, setMove] = useState('Ready');
  const canvas = useRef<HTMLCanvasElement>(null);
  const stage = useRef<Stage>(null);
  const still = useMediaQuery('(prefers-reduced-motion: reduce)', { noSsr: true });
  const moves = movesOf(unit);
  const open = state === 'loading' || state === 'ready';

  useEffect(() => {
    if (!open) return;
    let gone = false;
    const start = async () => {
      // Three.js is large, so only those who ask for the model load it.
      const { openStage } = await import('../three/stage');
      if (gone || !canvas.current) return;
      const opened = await openStage(canvas.current, UNIT_MODELS.get(unit.id)!, isCavalry(unit), movesOf(unit).get('Ready')!, still);
      if (gone) return opened.dispose();
      stage.current = opened;
      setState('ready');
      canvas.current?.focus({ preventScroll: true });
    };
    start().catch((e: unknown) => {
      console.error(e);
      if (!gone) setState('failed');
    });
    return () => {
      gone = true;
      stage.current?.dispose();
      stage.current = null;
    };
  }, [open, unit, still]);

  return (
    <div>
      <Box sx={{ position: 'relative', borderRadius: 1, overflow: 'hidden', bgcolor: 'var(--field)' }}>
        <Box sx={{ visibility: state === 'ready' ? 'hidden' : 'visible' }}><UnitPicture unit={unit} /></Box>
        {open && (
          <Box
            component="canvas"
            ref={canvas}
            tabIndex={0}
            role="img"
            aria-label={`${unit.name} in 3D. The left and right arrow keys turn the view.`}
            sx={{
              position: 'absolute', inset: 0, width: '100%', height: '100%', cursor: 'grab', visibility: state === 'ready' ? 'visible' : 'hidden',
              '&:active': { cursor: 'grabbing' },
              '&:focus-visible': { outline: '2px solid var(--men)', outlineOffset: -2 },
            }}
          />
        )}
        {state !== 'ready' && (
          <Button
            variant="contained"
            size="small"
            loading={state === 'loading'}
            loadingPosition="start"
            onClick={() => setState('loading')}
            sx={{ position: 'absolute', right: 12, bottom: 12 }}
          >
            {state === 'loading' ? 'Loading' : state === 'failed' ? 'Try again' : 'View in 3D'}
          </Button>
        )}
      </Box>
      {state === 'ready' && (
        <>
          <ToggleButtonGroup
            exclusive
            fullWidth
            size="small"
            color="primary"
            value={move}
            onChange={(_, m: string | null) => {
              if (!m) return;
              setMove(m);
              stage.current?.play(moves.get(m)!);
            }}
            aria-label="What he does"
            sx={{ mt: 1 }}
          >
            {[...moves.keys()].map((m) => <ToggleButton key={m} value={m}>{m}</ToggleButton>)}
          </ToggleButtonGroup>
          <Typography variant="body2" sx={{ mt: 1, color: 'text.secondary' }}>Drag to turn, scroll or pinch to come closer.</Typography>
        </>
      )}
      {state === 'failed' && <Typography variant="body2" role="alert" sx={{ mt: 1 }}>The 3D model could not be shown. It needs WebGL 2.</Typography>}
    </div>
  );
}
