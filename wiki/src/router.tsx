import { lazy } from 'react';
import { createBrowserRouter } from 'react-router';
import { Shell } from './components/Shell';
import { HomePage } from './pages/HomePage';
import { NotFoundPage } from './pages/NotFoundPage';

const UnitsPage = lazy(() => import('./pages/mechanics/UnitsPage'));
const UnitPage = lazy(() => import('./pages/mechanics/UnitPage'));
const ComparePage = lazy(() => import('./pages/mechanics/ComparePage'));
const CombatPage = lazy(() => import('./pages/mechanics/CombatPage'));
const TerrainPage = lazy(() => import('./pages/mechanics/TerrainPage'));
const SiegesPage = lazy(() => import('./pages/mechanics/SiegesPage'));
const FatiguePage = lazy(() => import('./pages/mechanics/FatiguePage'));
const MoralePage = lazy(() => import('./pages/mechanics/MoralePage'));
const AiPage = lazy(() => import('./pages/ai/AiPage'));
const StrengthPage = lazy(() => import('./pages/ai/StrengthPage'));
const BattlesPage = lazy(() => import('./pages/ai/BattlesPage'));
const ExperimentsPage = lazy(() => import('./pages/ai/ExperimentsPage'));

export const router = createBrowserRouter([
  {
    element: <Shell />,
    children: [
      { path: '/', element: <HomePage /> },
      { path: '/units', element: <UnitsPage /> },
      { path: '/units/:id', element: <UnitPage /> },
      { path: '/compare', element: <ComparePage /> },
      { path: '/combat', element: <CombatPage /> },
      { path: '/terrain', element: <TerrainPage /> },
      { path: '/sieges', element: <SiegesPage /> },
      { path: '/fatigue', element: <FatiguePage /> },
      { path: '/morale', element: <MoralePage /> },
      { path: '/ai', element: <AiPage /> },
      { path: '/ai/strength', element: <StrengthPage /> },
      { path: '/ai/battles', element: <BattlesPage /> },
      { path: '/ai/experiments', element: <ExperimentsPage /> },
      { path: '*', element: <NotFoundPage /> },
    ],
  },
]);
