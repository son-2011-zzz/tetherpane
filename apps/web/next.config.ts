import path from 'node:path';
import type { NextConfig } from 'next';

const nextConfig: NextConfig = {
  reactStrictMode: true,
  poweredByHeader: false,
  agentRules: false,
  devIndicators: process.env.TETHERPANE_E2E === '1' ? false : undefined,
  turbopack: {
    // The shared design tokens live at the workspace root.
    root: path.resolve(__dirname, '../..'),
  },
};

export default nextConfig;
