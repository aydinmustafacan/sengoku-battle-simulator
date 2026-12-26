import Button from '@mui/material/Button';
import { Link } from 'react-router';
import { Page } from '../components/Page';

export function NotFoundPage({ what = 'page' }: { what?: string }) {
  return (
    <Page title={`There is no such ${what}`} lead="The address may be misspelled, or it was renamed since the link was made.">
      <Button component={Link} to="/units" variant="contained" sx={{ mt: 3 }}>See all units</Button>
    </Page>
  );
}
