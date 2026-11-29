import type { Metadata } from 'next';
import Link from 'next/link';

export const metadata: Metadata = {
  title: 'Terms of Service',
  description:
    'TetherPane Terms of Service covering 4-tier fair-use licensing, seat and device limits, desktop/Android usage, 1-click cancellation, and acceptable use.',
};

const tierLimits = [
  {
    tier: 'Free — Local ($0 / forever)',
    pcs: '1 Windows PC',
    stream: '1080p @ 30 FPS on local LAN (no account required)',
    extras: 'Virtual Extended Display, offline STT/TTS, 1 Personal Voice slot, 5 MB attachments, 13-tool MCP',
  },
  {
    tier: 'Pro — Mobile & Relay ($4.99/mo or $49/yr)',
    pcs: 'Up to 2 Windows PCs',
    stream: '2K @ 60 FPS + E2EE 4G/5G Cloud Relay',
    extras: '20 MB attachments, 2 Personal Voice slots, 2-PC same-OS KVM + RAM clipboard',
  },
  {
    tier: 'Premium — Studio & Lock ($9.99/mo or $99/yr)',
    pcs: 'Up to 5 Windows PCs',
    stream: '4K @ 60 FPS + Priority E2EE Cloud Relay',
    extras: 'Unlimited chunked sync, 5 Personal Voice slots, hardware-bound Device Lock + instant 403 revoke',
  },
  {
    tier: 'Ultra — 4:4:4 & Multi-PC KVM ($19.90/mo or $199/yr)',
    pcs: 'Up to 10 Windows PCs',
    stream: '4K @ 120 FPS with Text-Sharp 4:4:4 chroma',
    extras: 'Wacom/stylus pressure & tilt, 4-edge 10-PC KVM mesh, unlimited local Personal Voice slots',
  },
];

export default function TermsOfServicePage() {
  return (
    <div className="mx-auto max-w-container px-4 py-12 sm:px-6 space-y-10">
      <header className="max-w-3xl border-b border-border pb-6">
        <p className="text-xs font-semibold uppercase tracking-wider text-accent">
          TetherPane Legal &amp; Licensing
        </p>
        <h1 className="mt-2 text-3xl font-bold tracking-tight text-text sm:text-4xl">
          Terms of Service
        </h1>
        <p className="mt-3 text-sm leading-relaxed text-text-muted">
          Effective date: November 29, 2026 · These terms govern your use of TetherPane software
          (Windows Host, Android Viewer, Voice &amp; MCP Bridge) and cloud control-plane services at{' '}
          <span className="font-mono text-xs text-text">tetherpane.com</span>.
        </p>
      </header>

      <section aria-labelledby="licensing-heading" className="space-y-4">
        <h2 id="licensing-heading" className="text-xl font-bold text-text">
          1. 4-Tier Fair-Use Licensing &amp; Seat / Device Limits
        </h2>
        <p className="max-w-3xl text-sm leading-relaxed text-text-muted">
          Each paid plan covers one individual seat for personal or solo workstation use. Free
          local use works without an account. The host device limit counts Windows PCs linked to
          the plan. Android viewers connect as paired clients.
        </p>

        <div role="region" aria-labelledby="licensing-heading" tabIndex={0}
          className="overflow-x-auto rounded-lg border border-border bg-surface-elevated shadow-card">
          <table className="w-full text-left text-sm">
            <thead>
              <tr className="border-b border-border bg-surface">
                <th className="px-4 py-3 font-semibold text-text">Plan</th>
                <th className="px-4 py-3 font-semibold text-text">Host PC Limit</th>
                <th className="px-4 py-3 font-semibold text-text">Streaming &amp; Relay</th>
                <th className="px-4 py-3 font-semibold text-text">Included Capabilities</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {tierLimits.map((row) => (
                <tr key={row.tier} className="align-top">
                  <td className="px-4 py-3 font-semibold text-text whitespace-nowrap">{row.tier}</td>
                  <td className="px-4 py-3 font-mono text-xs text-text whitespace-nowrap">{row.pcs}</td>
                  <td className="px-4 py-3 text-text-muted">{row.stream}</td>
                  <td className="px-4 py-3 text-text-muted">{row.extras}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      <section aria-labelledby="usage-heading" className="max-w-3xl space-y-3">
        <h2 id="usage-heading" className="text-xl font-bold text-text">
          2. Desktop &amp; Android Client Usage
        </h2>
        <p className="text-sm leading-relaxed text-text-muted">
          You may install TetherPane Host on Windows 10/11 machines and TetherPane Viewer on Android
          11+ devices that you own or have explicit written authorization to administer. You are
          responsible for safeguarding paired devices, reviewing QR pairing prompts, and promptly
          revoking lost or compromised devices from{' '}
          <Link href="/dashboard" className="font-semibold text-accent hover:underline">
            your Dashboard
          </Link>
          .
        </p>
      </section>

      <section aria-labelledby="billing-heading" className="max-w-3xl space-y-3">
        <h2 id="billing-heading" className="text-xl font-bold text-text">
          3. Billing, Renewals &amp; 1-Click Cancellation
        </h2>
        <ul className="list-disc pl-5 space-y-1.5 text-sm text-text-muted">
          <li>
            <strong>Renewals.</strong> Paid subscriptions renew at the interval shown at purchase.
            Web purchases use Stripe and in-app Android purchases use Google Play.
          </li>
          <li>
            <strong>Cancellation.</strong> To cancel a web subscription, open the Stripe Customer
            Portal from{' '}
            <Link href="/billing" className="font-semibold text-accent hover:underline">
              Billing
            </Link>{' '}
            . Cancel in-app Android subscriptions in Google Play.
          </li>
          <li>
            <strong>Free local features.</strong> Canceling a paid tier downgrades your
            account to the Free tier at the end of the current billing period; local Wi-Fi remote
            desktop, virtual display, and offline voice continue working at $0.
          </li>
          <li>
            <strong>Account erasure.</strong> Start account deletion in{' '}
            <Link href="/account#gdpr" className="font-semibold text-accent hover:underline">
              Account Settings
            </Link>{' '}
            . Deletion removes TetherPane’s account records and requests cancellation of active Stripe billing.
          </li>
        </ul>
      </section>

      <section aria-labelledby="acceptable-use-heading" className="max-w-3xl space-y-3">
        <h2 id="acceptable-use-heading" className="text-xl font-bold text-text">
          4. Acceptable Use
        </h2>
        <p className="text-sm leading-relaxed text-text-muted">
          You agree not to use TetherPane or its E2EE cloud relay infrastructure to:
        </p>
        <ul className="list-disc pl-5 space-y-1.5 text-sm text-text-muted">
          <li>Access, monitor, or control any computer or network without explicit authorization.</li>
          <li>Distribute malware, launch denial-of-service traffic, or resell relay bandwidth as a public proxy.</li>
          <li>Forge, tamper with, or bypass Ed25519 entitlement tickets, Device Lock, or revocation checks.</li>
          <li>Violate applicable export control, privacy, or intellectual property laws.</li>
        </ul>
      </section>

      <section aria-labelledby="contact-heading" className="max-w-3xl space-y-3 border-t border-border pt-6">
        <h2 id="contact-heading" className="text-xl font-bold text-text">
          5. Contact
        </h2>
        <p className="text-sm text-text-muted">
          See also our{' '}
          <Link href="/privacy" className="font-semibold text-accent hover:underline">
            Privacy Policy
          </Link>
          . Legal or billing inquiries:{' '}
          <a
            href="mailto:support@tetherpane.com"
            className="font-mono text-xs font-semibold text-accent hover:underline"
          >
            support@tetherpane.com
          </a>
          .
        </p>
      </section>
    </div>
  );
}
