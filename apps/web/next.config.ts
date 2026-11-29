import type { NextConfig } from 'next';

const nextConfig: NextConfig = {
  reactStrictMode: true,
  poweredByHeader: false,
  devIndicators: process.env.TETHERPANE_E2E === '1' ? false : undefined,
  experimental: {
    externalDir: true,
  },
};

export default nextConfig;
