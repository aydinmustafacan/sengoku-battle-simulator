import CloseIcon from '@mui/icons-material/Close';
import DarkModeIcon from '@mui/icons-material/DarkModeOutlined';
import LightModeIcon from '@mui/icons-material/LightModeOutlined';
import MenuIcon from '@mui/icons-material/Menu';
import Box from '@mui/material/Box';
import CircularProgress from '@mui/material/CircularProgress';
import Drawer from '@mui/material/Drawer';
import IconButton from '@mui/material/IconButton';
import Link from '@mui/material/Link';
import { useColorScheme } from '@mui/material/styles';
import Typography from '@mui/material/Typography';
import { Suspense, useState } from 'react';
import { Link as RouterLink, NavLink, Outlet, ScrollRestoration } from 'react-router';
import { NAVIGATION } from '../navigation';

const WIDTH = 248;

function ThemeSwitch() {
  const { mode, systemMode, setMode } = useColorScheme();
  const dark = (mode === 'system' ? systemMode : mode) === 'dark';
  return (
    <IconButton color="inherit" onClick={() => setMode(dark ? 'light' : 'dark')} aria-label={dark ? 'Use light colours' : 'Use dark colours'}>
      {dark ? <LightModeIcon /> : <DarkModeIcon />}
    </IconButton>
  );
}

function Navigation({ onNavigate }: { onNavigate?: () => void }) {
  return (
    <Box component="nav" aria-label="Wiki pages" sx={{ px: 1.5, pb: 3 }}>
      {NAVIGATION.map(({ part, pages }) => (
        <Box key={part} sx={{ mt: 3 }}>
          <Typography component="h2" sx={{ px: 1.5, mb: 0.5, fontFamily: 'h2.fontFamily', fontWeight: 700 }}>{part}</Typography>
          <Box component="ul" sx={{ m: 0, p: 0, listStyle: 'none' }}>
            {pages.map((page) => (
              <li key={page.path}>
                <Box
                  component={NavLink}
                  to={page.path}
                  end
                  onClick={onNavigate}
                  sx={{
                    display: 'block', px: 1.5, py: 0.75, borderRadius: 1, color: '#c5d3e0', textDecoration: 'none',
                    '&:hover': { bgcolor: 'rgba(255,255,255,0.07)', color: '#fff' },
                    '&.active': { bgcolor: 'rgba(255,255,255,0.13)', color: '#fff', fontWeight: 700 },
                    '&:focus-visible': { outline: '2px solid #fff', outlineOffset: -2 },
                  }}
                >
                  {page.title}
                </Box>
              </li>
            ))}
          </Box>
        </Box>
      ))}
    </Box>
  );
}

const Home = ({ onNavigate }: { onNavigate?: () => void }) => (
  <Link component={RouterLink} to="/" onClick={onNavigate} underline="none" color="inherit" sx={{ fontFamily: 'h2.fontFamily', fontWeight: 700, fontSize: '1.15rem', lineHeight: 1.25 }}>
    Sengoku Battle Simulator
  </Link>
);

export function Shell() {
  const [open, setOpen] = useState(false);
  const close = () => setOpen(false);
  return (
    <Box sx={{ display: { md: 'flex' }, minHeight: '100vh' }}>
      <Link href="#content" sx={{ position: 'absolute', left: -9999, '&:focus': { left: 8, top: 8, zIndex: 2000, bgcolor: 'background.paper', p: 1 } }}>
        Skip to the page
      </Link>

      <Box component="header" sx={{ bgcolor: 'var(--nav)', color: '#fff', width: { md: WIDTH }, flexShrink: 0 }}>
        <Box sx={{ position: { md: 'sticky' }, top: 0, maxHeight: { md: '100vh' }, overflowY: 'auto' }}>
          <Box sx={{ display: 'flex', alignItems: 'center', gap: 1, pl: { xs: 1, md: 3 }, pr: 1.5, pt: { xs: 1, md: 2.5 }, pb: { xs: 1, md: 0 } }}>
            <IconButton color="inherit" onClick={() => setOpen(true)} aria-label="Open the list of pages" sx={{ display: { md: 'none' } }}>
              <MenuIcon />
            </IconButton>
            <Box sx={{ flexGrow: 1 }}><Home /></Box>
            <ThemeSwitch />
          </Box>
          <Box sx={{ display: { xs: 'none', md: 'block' } }}><Navigation /></Box>
        </Box>
      </Box>

      <Drawer open={open} onClose={close} slotProps={{ paper: { sx: { width: 290, bgcolor: 'var(--nav)', backgroundImage: 'none', color: '#fff' } } }}>
        <Box sx={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', pl: 3, pr: 1, pt: 1.5 }}>
          <Home onNavigate={close} />
          <IconButton color="inherit" onClick={close} aria-label="Close the list of pages"><CloseIcon /></IconButton>
        </Box>
        <Navigation onNavigate={close} />
      </Drawer>

      <Box component="main" id="content" tabIndex={-1} sx={{ flexGrow: 1, minWidth: 0, outline: 'none' }}>
        <Box sx={{ maxWidth: 1240, mx: 'auto', px: { xs: 2, sm: 4 }, pt: { xs: 3, md: 5 }, pb: 10 }}>
          <Suspense fallback={<CircularProgress aria-label="Loading the page" sx={{ mt: 8 }} />}>
            <Outlet />
          </Suspense>
        </Box>
      </Box>
      <ScrollRestoration />
    </Box>
  );
}
