import React from 'react';
import Link from 'next/link';

export function SiteFooter() {
  return (
    <footer className="border-t border-border bg-surface">
      <div className="mx-auto max-w-container px-4 py-10 sm:px-6">
        <div className="grid gap-8 sm:grid-cols-2 lg:grid-cols-4">
          <div>
            <p className="text-sm font-bold text-text">StageDesk</p>
            <p className="mt-2 text-xs leading-relaxed text-text-muted">
              Low-latency local-first remote desktop, virtual extended display, and end-to-end encrypted cloud relay for Windows and Android.
            </p>
          </div>
          <div>
            <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">Product</p>
            <ul className="mt-3 space-y-2 text-sm text-text-muted">
              <li><Link href="/pricing" className="hover:text-text">Pricing & Tiers</Link></li>
              <li><Link href="/preview-stream" className="hover:text-text">Browser Stream Preview</Link></li>
              <li><Link href="/design" className="hover:text-text">Design System</Link></li>
            </ul>
          </div>
          <div>
            <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">Account</p>
            <ul className="mt-3 space-y-2 text-sm text-text-muted">
              <li><Link href="/dashboard" className="hover:text-text">Host & Device Dashboard</Link></li>
              <li><Link href="/billing" className="hover:text-text">Billing & Invoices</Link></li>
              <li><Link href="/account" className="hover:text-text">Account & GDPR Deletion</Link></li>
            </ul>
          </div>
          <div>
            <p className="text-xs font-semibold uppercase tracking-wider text-text-muted">Security & Legal</p>
            <ul className="mt-3 space-y-2 text-sm text-text-muted">
              <li><Link href="/#security" className="hover:text-text">Zero-Knowledge E2EE Relay</Link></li>
              <li><Link href="/account#gdpr" className="hover:text-text">Privacy & Data Deletion</Link></li>
              <li><Link href="/pricing#faq" className="hover:text-text">Subscription Terms</Link></li>
            </ul>
          </div>
        </div>
        <div className="mt-8 border-t border-border pt-6 text-xs text-text-muted flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
          <p>© {new Date().getFullYear()} StageDesk (Clean-Room Placeholder Build). All rights reserved.</p>
          <p>Processors: Stripe, Supabase, Resend, Fly.io (zero plaintext media retention).</p>
        </div>
      </div>
    </footer>
  );
}
