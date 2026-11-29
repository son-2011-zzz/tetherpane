import React from 'react';
import Link from 'next/link';

export function SiteFooter() {
  return (
    <footer className="border-t border-border bg-surface">
      <div className="mx-auto max-w-container px-4 py-10 sm:px-6">
        <div className="grid gap-8 sm:grid-cols-2 lg:grid-cols-4">
          <div>
            <div className="flex items-center gap-2">
              <img
                src="/icon.svg"
                alt=""
                width={22}
                height={22}
                aria-hidden="true"
                className="h-5 w-5 rounded-sm"
              />
              <p className="text-sm font-bold text-text">TetherPane</p>
            </div>
            <p className="mt-2 text-xs leading-relaxed text-text-muted">
              Crisp 4:4:4 Windows remote &amp; virtual display for Android, paired with 100% local
              voice, 13-tool MCP automation, and zero-knowledge E2EE cloud relay.
            </p>
          </div>
          <div>
            <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">Product</p>
            <ul className="mt-3 space-y-2 text-sm text-text-muted">
              <li><Link href="/pricing" className="hover:text-text">Pricing &amp; Tiers</Link></li>
              <li><Link href="/preview-stream" className="hover:text-text">Live Stream Preview</Link></li>
              <li><Link href="/design" className="hover:text-text">Design System</Link></li>
            </ul>
          </div>
          <div>
            <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">Account</p>
            <ul className="mt-3 space-y-2 text-sm text-text-muted">
              <li><Link href="/dashboard" className="hover:text-text">Host &amp; Device Dashboard</Link></li>
              <li><Link href="/billing" className="hover:text-text">Billing &amp; 1-Click Cancel</Link></li>
              <li><Link href="/account#gdpr" className="hover:text-text">Account &amp; GDPR Erasure</Link></li>
            </ul>
          </div>
          <div>
            <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">Security &amp; Legal</p>
            <ul className="mt-3 space-y-2 text-sm text-text-muted">
              <li><Link href="/privacy" className="hover:text-text">Privacy Policy</Link></li>
              <li><Link href="/terms" className="hover:text-text">Terms of Service</Link></li>
              <li><Link href="/#security" className="hover:text-text">Zero-Knowledge E2EE Relay</Link></li>
            </ul>
          </div>
        </div>
        <div className="mt-8 border-t border-border pt-6 text-xs text-text-muted flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
          <p>© {new Date().getFullYear()} TetherPane (tetherpane.com). All rights reserved.</p>
          <p>
            Subprocessors: Vercel, Supabase, Stripe, Google Play, Fly.io, Resend (zero cloud voice or
            plaintext media retention).
          </p>
        </div>
      </div>
    </footer>
  );
}
