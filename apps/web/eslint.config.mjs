import next from 'eslint-config-next';

const config = [
  ...next,
  { ignores: ['test-results/**'] },
  // Keep the new hooks diagnostic visible while migrating the existing UI.
  { rules: { 'react-hooks/set-state-in-effect': 'warn' } },
];

export default config;
