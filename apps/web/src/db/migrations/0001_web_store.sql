-- Apply after replica/schema.sql and before starting the web server with DATABASE_URL.
-- Use a server-only database role that can bypass the replica's client-facing RLS.
BEGIN;

CREATE TABLE profile_credentials (
  user_id uuid PRIMARY KEY REFERENCES profiles(id) ON DELETE CASCADE,
  password_hash text NOT NULL
);
ALTER TABLE profile_credentials ENABLE ROW LEVEL SECURITY;

ALTER TABLE relay_sessions ADD COLUMN priority integer NOT NULL DEFAULT 1
  CHECK (priority BETWEEN 1 AND 3);

CREATE TABLE invoices (
  id text PRIMARY KEY,
  user_id uuid NOT NULL REFERENCES profiles(id) ON DELETE CASCADE,
  amount_cents integer NOT NULL CHECK (amount_cents >= 0),
  currency text NOT NULL,
  status text NOT NULL CHECK (status IN ('paid', 'open', 'void')),
  description text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX idx_invoices_user_created ON invoices (user_id, created_at DESC);
ALTER TABLE invoices ENABLE ROW LEVEL SECURITY;
CREATE POLICY invoices_owner_select ON invoices FOR SELECT USING (auth.uid() = user_id);

-- Deduplication uses the provider and event ID. Old payloads can contain customer secrets.
UPDATE billing_webhook_events SET payload = '{}' WHERE payload <> '{}';

COMMIT;
