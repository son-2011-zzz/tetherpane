import type { Metadata } from 'next';
import Link from 'next/link';
import { Lock, MicOff, Server, ShieldCheck, Trash2 } from 'lucide-react';

export const metadata: Metadata = {
  title: 'Privacy Policy',
  description:
    'How TetherPane protects your privacy with 100% local voice/STT/TTS/MCP processing, automatic raw WAV audio purge, zero-knowledge E2EE cloud relay, and 1-click GDPR deletion.',
};

const subprocessors = [
  {
    name: 'Vercel',
    role: 'Web portal and API hosting',
    data: 'Web requests, account session metadata, and service logs for the TetherPane portal.',
    retention: 'Service logs are subject to the production hosting configuration.',
  },
  {
    name: 'Supabase',
    role: 'Authentication & PostgreSQL account metadata',
    data: 'Account email, display name, subscription tier, linked host fingerprints, and paired device public-key fingerprints protected by Row Level Security.',
    retention: 'Account records are removed when you delete your TetherPane account.',
  },
  {
    name: 'Stripe',
    role: 'Web subscription billing & Customer Portal',
    data: 'Payment method tokens, billing address, subscription state, and invoices for web plans.',
    retention: 'Stripe manages its billing records. TetherPane requests cancellation of active web subscriptions when the account is deleted.',
  },
  {
    name: 'Google Play',
    role: 'Android in-app billing & RTDN verification',
    data: 'Purchase tokens, SKU identifiers, and renewal notifications for Android subscriptions.',
    retention: 'Verified server-side for entitlement sync; managed under Google Play billing policies.',
  },
  {
    name: 'Fly.io',
    role: 'Regional zero-knowledge E2EE cloud relay',
    data: 'Opaque ciphertext packets routed between paired hosts and clients when roaming over 4G/5G.',
    retention: 'Stream payloads are forwarded in memory and are never retained by the relay.',
  },
  {
    name: 'Resend',
    role: 'Transactional email delivery',
    data: 'Recipient email address for verification, password resets, billing receipts, device revocation alerts, and GDPR deletion confirmations.',
    retention: 'Resend processes delivery records for transactional messages.',
  },
];

export default function PrivacyPolicyPage() {
  return (
    <div className="mx-auto max-w-container px-4 py-12 sm:px-6 space-y-10">
      <header className="max-w-3xl border-b border-border pb-6">
        <p className="text-xs font-semibold uppercase tracking-wider text-accent">
          TetherPane Legal &amp; Privacy
        </p>
        <h1 className="mt-2 text-3xl font-bold tracking-tight text-text sm:text-4xl">
          Privacy Policy
        </h1>
        <p className="mt-3 text-sm leading-relaxed text-text-muted">
          Effective date: November 29, 2026 · Applies to TetherPane Windows Host, Android Viewer,
          local Voice &amp; MCP Bridge, and the web portal at{' '}
          <span className="font-mono text-xs text-text">tetherpane.com</span>.
        </p>
      </header>

      {/* Core Architectural Guarantees */}
      <section aria-labelledby="architecture-heading" className="space-y-5">
        <h2 id="architecture-heading" className="text-xl font-bold text-text">
          1. Local-First Privacy Architecture
        </h2>
        <div className="grid gap-5 md:grid-cols-2">
          <article className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
            <div className="flex items-center gap-2 text-accent">
              <MicOff className="h-5 w-5" aria-hidden="true" />
              <h3 className="text-base font-semibold text-text">
                100% Local Voice, STT, TTS &amp; MCP Processing
              </h3>
            </div>
            <p className="mt-2 text-sm leading-relaxed text-text-muted">
              Speech-to-text (STT), neural text-to-speech (TTS), actionable transcript cards, and
              all 13 MCP tools run on your own hardware. Voice processing requires no audio
              uploads. If you choose cloud relay, encrypted desktop media transits the relay.
            </p>
          </article>

          <article className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
            <div className="flex items-center gap-2 text-accent">
              <Trash2 className="h-5 w-5" aria-hidden="true" />
              <h3 className="text-base font-semibold text-text">
                Automatic Raw WAV Audio Purge After Voice Cloning
              </h3>
            </div>
            <p className="mt-2 text-sm leading-relaxed text-text-muted">
              When you record a short clip to build a local Personal Voice slot, TetherPane extracts
              a compact local speaker-embedding vector on your machine and permanently purges the
              raw WAV recording immediately after extraction finishes.
            </p>
          </article>

          <article className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
            <div className="flex items-center gap-2 text-accent">
              <Lock className="h-5 w-5" aria-hidden="true" />
              <h3 className="text-base font-semibold text-text">
                Zero-knowledge end-to-end encrypted cloud relay
              </h3>
            </div>
            <p className="mt-2 text-sm leading-relaxed text-text-muted">
              Remote sessions negotiate ephemeral <code className="font-mono text-xs">X25519</code>{' '}
              keys directly between your Windows host and paired client. The current stream
              protocol uses <code className="font-mono text-xs">AES-256-GCM</code> to encrypt
              media frames. The relay design also specifies{' '}
              <code className="font-mono text-xs">ChaCha20-Poly1305</code> as an endpoint cipher.
              Relay nodes forward opaque stream data without access to your decryption keys.
            </p>
          </article>

          <article className="rounded-lg border border-border bg-surface-elevated p-5 shadow-card">
            <div className="flex items-center gap-2 text-accent">
              <ShieldCheck className="h-5 w-5" aria-hidden="true" />
              <h3 className="text-base font-semibold text-text">
                Zero Unsolicited Telemetry &amp; Account-Free LAN Mode
              </h3>
            </div>
            <p className="mt-2 text-sm leading-relaxed text-text-muted">
              TetherPane ships with zero advertising SDKs, zero background behavioral analytics, and
              zero keystroke or screenshot telemetry. Local Wi-Fi streaming, virtual displays, and
              offline voice work indefinitely without signing in or creating a cloud account.
            </p>
          </article>
        </div>
      </section>

      {/* Subprocessors */}
      <section aria-labelledby="subprocessors-heading" className="space-y-4">
        <div className="flex items-center gap-2">
          <Server className="h-5 w-5 text-accent" aria-hidden="true" />
          <h2 id="subprocessors-heading" className="text-xl font-bold text-text">
            2. Infrastructure Subprocessors
          </h2>
        </div>
        <p className="max-w-3xl text-sm text-text-muted">
          When you opt into a cloud account, paid subscription, or 4G/5G relay, TetherPane uses
          the infrastructure subprocessors listed below:
        </p>

        <div role="region" aria-labelledby="subprocessors-heading" tabIndex={0}
          className="overflow-x-auto rounded-lg border border-border bg-surface-elevated shadow-card">
          <table className="w-full text-left text-sm">
            <thead>
              <tr className="border-b border-border bg-surface">
                <th className="px-4 py-3 font-semibold text-text">Subprocessor</th>
                <th className="px-4 py-3 font-semibold text-text">Purpose</th>
                <th className="px-4 py-3 font-semibold text-text">Data Processed</th>
                <th className="px-4 py-3 font-semibold text-text">Retention</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-border">
              {subprocessors.map((sp) => (
                <tr key={sp.name} className="align-top">
                  <td className="px-4 py-3 font-semibold text-text whitespace-nowrap">{sp.name}</td>
                  <td className="px-4 py-3 text-text">{sp.role}</td>
                  <td className="px-4 py-3 text-text-muted">{sp.data}</td>
                  <td className="px-4 py-3 text-text-muted">{sp.retention}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>

      {/* Data We Do Not Collect */}
      <section aria-labelledby="not-collected-heading" className="max-w-3xl space-y-3">
        <h2 id="not-collected-heading" className="text-xl font-bold text-text">
          3. What TetherPane Never Stores on Servers
        </h2>
        <ul className="list-disc pl-5 space-y-1.5 text-sm text-text-muted">
          <li>Plaintext desktop video frames, audio streams, or microphone recordings.</li>
          <li>Raw WAV voice-cloning samples (purged locally immediately after embedding extraction).</li>
          <li>Passwords, API keys, or secrets detected on-device (auto-redacted in transcript cards).</li>
          <li>KVM clipboard contents (transferred in host/peer RAM only, never persisted to disk or cloud).</li>
          <li>Unsolicited usage telemetry, advertising IDs, or cross-app tracking cookies.</li>
        </ul>
      </section>

      {/* GDPR & Instant Deletion */}
      <section
        aria-labelledby="gdpr-heading"
        className="rounded-lg border border-border bg-surface p-6 space-y-3 max-w-3xl"
      >
        <h2 id="gdpr-heading" className="text-xl font-bold text-text">
          4. Your Data Rights &amp; 1-Click GDPR Account Deletion
        </h2>
        <p className="text-sm leading-relaxed text-text-muted">
          You may inspect, update, or permanently delete your account at any time directly from your{' '}
          <Link href="/account#gdpr" className="font-semibold text-accent hover:underline">
            Account Settings (/account)
          </Link>
          . The Delete Account action removes linked PCs, paired devices, KVM layouts, and account
          audit logs, revokes entitlements, and requests termination of active relay tunnels.
          Web subscription cancellation is handled through Stripe. Manage Google Play subscriptions
          through Google Play.
        </p>
        <p className="text-sm text-text-muted">
          Questions or privacy requests? Email{' '}
          <a
            href="mailto:privacy@tetherpane.com"
            className="font-mono text-xs font-semibold text-accent hover:underline"
          >
            privacy@tetherpane.com
          </a>
          .
        </p>
      </section>
    </div>
  );
}
