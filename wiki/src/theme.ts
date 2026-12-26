import { createTheme } from '@mui/material/styles';
import type {} from '@mui/x-data-grid/themeAugmentation';

const DISPLAY = '"Kaisei Tokumin", "Hiragino Mincho ProN", serif';
const TEXT = '"Zen Kaku Gothic New", "Hiragino Sans", system-ui, sans-serif';

/** Indigo cloth, pale celadon paper and the moss of the field that the units stand on. */
export const theme = createTheme({
  cssVariables: { colorSchemeSelector: 'class' },
  colorSchemes: {
    light: {
      palette: {
        primary: { main: '#274b7a' },
        background: { default: '#eaf0ec', paper: '#ffffff' },
        text: { primary: '#17262e', secondary: '#50626b' },
        divider: '#d3dcd7',
      },
    },
    dark: {
      palette: {
        primary: { main: '#93b8e6' },
        background: { default: '#0f181f', paper: '#16222b' },
        text: { primary: '#e6edea', secondary: '#9db0b4' },
        divider: '#2a3a44',
      },
    },
  },
  shape: { borderRadius: 4 },
  typography: {
    fontFamily: TEXT,
    fontSize: 15,
    h1: { fontFamily: DISPLAY, fontWeight: 700, fontSize: 'clamp(2rem, 1.5rem + 2vw, 2.9rem)', lineHeight: 1.15 },
    h2: { fontFamily: DISPLAY, fontWeight: 700, fontSize: '1.6rem', lineHeight: 1.25 },
    h3: { fontWeight: 700, fontSize: '1.1rem', lineHeight: 1.35 },
    body1: { lineHeight: 1.65 },
    button: { textTransform: 'none', fontWeight: 700 },
  },
  components: {
    MuiCssBaseline: {
      styleOverrides: {
        ':root': {
          '--series-1': '#257de0',
          '--series-2': '#f47230',
          '--series-3': '#00b894',
          '--grid-line': '#e2e8e5',
          '--axis-line': '#b9c5c0',
          '--field': '#46583c',
          '--field-line': '#566a4a',
          '--men': '#f7efd2',
          '--nav': '#1b2f47',
        },
        '.dark': {
          '--series-1': '#338ced',
          '--series-2': '#e76624',
          '--series-3': '#00a888',
          '--grid-line': '#263640',
          '--axis-line': '#43545e',
          '--field': '#3b4b34',
          '--field-line': '#495b40',
          '--men': '#efe4bd',
          '--nav': '#14263a',
        },
      },
    },
    MuiButtonBase: { styleOverrides: { root: { '&:focus-visible': { outline: '2px solid currentColor', outlineOffset: 2 } } } },
    MuiTableCell: { styleOverrides: { head: { fontWeight: 700 } } },
  },
});

export const SERIES = ['var(--series-1)', 'var(--series-2)', 'var(--series-3)'] as const;
