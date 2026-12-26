import Box from '@mui/material/Box';
import Link from '@mui/material/Link';
import Typography from '@mui/material/Typography';
import { Link as RouterLink } from 'react-router';
import { BattleLine } from '../components/BattleLine';
import { Page } from '../components/Page';
import { NAVIGATION } from '../navigation';

export function HomePage() {
  return (
    <Page
      title="How battles are won"
      lead="Every man in the Sengoku Battle Simulator is simulated on his own. This wiki explains the rules he fights by, and measures the commander you fight against."
    >
      <BattleLine />
      <Box sx={{ mt: 6, display: 'grid', gap: { xs: 5, md: 7 }, gridTemplateColumns: { md: '1fr 1fr' } }}>
        {NAVIGATION.map(({ part, about, pages }) => (
          <section key={part}>
            <Typography variant="h2">{part}</Typography>
            <Typography sx={{ color: 'text.secondary' }}>{about}</Typography>
            <Box component="ul" sx={{ listStyle: 'none', p: 0, m: 0, mt: 2 }}>
              {pages.map((page) => (
                <Box component="li" key={page.path} sx={{ py: 1.25, borderTop: 1, borderColor: 'divider' }}>
                  <Link component={RouterLink} to={page.path} sx={{ fontWeight: 700, fontSize: '1.05rem' }}>{page.title}</Link>
                  <Box sx={{ color: 'text.secondary' }}>{page.about}</Box>
                </Box>
              ))}
            </Box>
          </section>
        ))}
      </Box>
    </Page>
  );
}
