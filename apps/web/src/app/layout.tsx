import type { Metadata } from 'next';
import { Inter, JetBrains_Mono } from 'next/font/google';
import './globals.css';
import { SiteHeader } from '@/components/layout/SiteHeader';
import { SiteFooter } from '@/components/layout/SiteFooter';

const inter = Inter({
  subsets: ['latin'],
  variable: '--font-sans',
  display: 'swap',
});

const jetbrainsMono = JetBrains_Mono({
  subsets: ['latin'],
  variable: '--font-mono',
  display: 'swap',
});

const appUrl = process.env.NEXT_PUBLIC_APP_URL || 'https://tetherpane.com';

export const metadata: Metadata = {
  metadataBase: new URL(appUrl),
  title: {
    default: 'TetherPane — Crisp 4:4:4 Remote Display & Local AI Voice',
    template: '%s | TetherPane',
  },
  description:
    'Turn any Android phone or tablet into a low-latency Windows monitor, HiDPI virtual extended display, and 100% local voice & MCP bridge — zero cloud audio uploads, zero VPN plumbing.',
  icons: {
    icon: [{ url: '/icon.svg', type: 'image/svg+xml' }],
    shortcut: '/icon.svg',
  },
  openGraph: {
    type: 'website',
    siteName: 'TetherPane',
    url: appUrl,
    title: 'TetherPane — Crisp 4:4:4 Remote Display & Local AI Voice',
    description:
      'Stream crisp 4:4:4 Windows displays over local Wi-Fi or zero-knowledge E2EE 4G/5G relay with 100% local voice and 13-tool MCP control.',
    images: [
      {
        url: '/og-card.svg',
        width: 1200,
        height: 630,
        alt: 'TetherPane — Crisp 4:4:4 remote screens and local AI voice, tethered to your desk.',
      },
    ],
  },
  twitter: {
    card: 'summary_large_image',
    title: 'TetherPane — Crisp 4:4:4 Remote Display & Local AI Voice',
    description:
      'Low-latency 4:4:4 Windows remote & virtual display for Android with 100% local voice and MCP control.',
    images: ['/og-card.svg'],
  },
};

export default function RootLayout({
  children,
}: Readonly<{
  children: React.ReactNode;
}>) {
  return (
    <html lang="en" className={`${inter.variable} ${jetbrainsMono.variable}`}>
      <body className="flex min-h-screen flex-col bg-bg text-text font-sans">
        <a
          href="#main-content"
          className="sr-only focus:not-sr-only focus:fixed focus:top-2 focus:left-2 focus:z-50 focus:rounded-md focus:bg-accent focus:px-3 focus:py-2 focus:text-sm focus:font-semibold focus:text-on-accent"
        >
          Skip to main content
        </a>
        <SiteHeader />
        <main id="main-content" className="flex-1">
          {children}
        </main>
        <SiteFooter />
      </body>
    </html>
  );
}
