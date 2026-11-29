-- Clean-room PostgreSQL schema for Full Suite SaaS (Remote Desktop, Extended Display, KVM, Voice, Chat, MCP/Workflows)
-- Designed for Supabase / PostgreSQL with Row Level Security (RLS)

create extension if not exists pgcrypto;

-- 1. User profiles (1-to-1 with Supabase auth.users.id)
create table profiles (
  id uuid primary key default gen_random_uuid(),
  email text not null unique,
  display_name text not null default '',
  auth_provider text not null default 'email'
    check (auth_provider in ('email', 'google')),
  deleted_at timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index idx_profiles_email on profiles (email);

alter table profiles enable row level security;
create policy profiles_owner_select on profiles
  for select using (auth.uid() = id);
create policy profiles_owner_update on profiles
  for update using (auth.uid() = id) with check (auth.uid() = id);

-- 2. Subscriptions (1-to-1 active billing state per user)
create table subscriptions (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null unique references profiles(id) on delete cascade,
  tier text not null default 'free'
    check (tier in ('free', 'pro', 'premium', 'ultra')),
  provider text not null default 'none'
    check (provider in ('none', 'stripe', 'google_play')),
  provider_customer_id text,
  provider_sub_id text,
  status text not null default 'active'
    check (status in ('active', 'past_due', 'canceled', 'expired')),
  price_cents integer not null default 0 check (price_cents >= 0),
  currency text not null default 'usd',
  current_period_end timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index idx_subscriptions_user_id on subscriptions (user_id);
create index idx_subscriptions_provider_sub on subscriptions (provider, provider_sub_id);

alter table subscriptions enable row level security;
create policy subscriptions_owner_select on subscriptions
  for select using (auth.uid() = user_id);

-- 3. Idempotent webhook ledger (service role only)
create table billing_webhook_events (
  id uuid primary key default gen_random_uuid(),
  provider text not null check (provider in ('stripe', 'google_play')),
  external_event_id text not null,
  event_type text not null,
  payload jsonb not null default '{}',
  processed_at timestamptz not null default now(),
  created_at timestamptz not null default now(),
  unique (provider, external_event_id)
);
create index idx_billing_webhooks_provider_created on billing_webhook_events (provider, created_at desc);

alter table billing_webhook_events enable row level security;
-- No authenticated/anon user policy: accessible only via Postgres service_role.

-- 4. Linked Windows host PCs (tier-capped: free=1, pro=2, premium=5, ultra=10)
create table hosts (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  name text not null,
  hardware_fp_hash text not null,
  os_platform text not null default 'windows'
    check (os_platform in ('windows')),
  app_version text not null default '0.1.0',
  monitors_count integer not null default 1 check (monitors_count >= 0),
  vdd_installed boolean not null default false,
  uac_service_enabled boolean not null default false,
  relay_online boolean not null default false,
  last_seen_at timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (user_id, hardware_fp_hash)
);
create index idx_hosts_user_id on hosts (user_id);
create index idx_hosts_last_seen on hosts (user_id, last_seen_at desc);

alter table hosts enable row level security;
create policy hosts_owner_all on hosts
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 5. Paired client devices (Android devices with Device Lock & revocation support)
create table client_devices (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid references hosts(id) on delete set null,
  device_name text not null,
  platform text not null default 'android'
    check (platform in ('android', 'web_preview')),
  public_key_fp text not null,
  device_lock_enforced boolean not null default false,
  status text not null default 'active'
    check (status in ('active', 'revoked')),
  revoked_at timestamptz,
  last_seen_at timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  unique (user_id, public_key_fp)
);
create index idx_client_devices_user_id on client_devices (user_id);
create index idx_client_devices_host_id on client_devices (host_id);
create index idx_client_devices_status on client_devices (user_id, status);

alter table client_devices enable row level security;
create policy client_devices_owner_all on client_devices
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 6. Short-lived QR pairing invites
create table pairing_invites (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid not null references hosts(id) on delete cascade,
  nonce_hash text not null,
  lan_addrs jsonb not null default '[]',
  host_public_key text not null,
  expires_at timestamptz not null,
  consumed_at timestamptz,
  consumed_by_device_id uuid references client_devices(id) on delete set null,
  created_at timestamptz not null default now()
);
create index idx_pairing_invites_user_id on pairing_invites (user_id);
create index idx_pairing_invites_host_expires on pairing_invites (host_id, expires_at);

alter table pairing_invites enable row level security;
create policy pairing_invites_owner_all on pairing_invites
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 7. Signed offline-grace entitlement tickets (Ed25519)
create table entitlement_tickets (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid not null references hosts(id) on delete cascade,
  tier text not null check (tier in ('free', 'pro', 'premium', 'ultra')),
  max_pcs integer not null check (max_pcs >= 1),
  max_res_w integer not null check (max_res_w >= 1280),
  max_res_h integer not null check (max_res_h >= 720),
  max_fps integer not null check (max_fps >= 30),
  allow_relay boolean not null default false,
  allow_444_stylus boolean not null default false,
  allow_device_lock boolean not null default false,
  kvm_mode text not null default 'none'
    check (kvm_mode in ('none', 'same_os_2', 'cross_os_2', 'multi_4edge')),
  issued_at timestamptz not null default now(),
  expires_at timestamptz not null,
  signature_ed25519 text not null,
  revoked_at timestamptz,
  created_at timestamptz not null default now(),
  constraint chk_ticket_expiry check (expires_at > issued_at)
);
create index idx_entitlement_tickets_user_id on entitlement_tickets (user_id);
create index idx_entitlement_tickets_host_expires on entitlement_tickets (host_id, expires_at desc);

alter table entitlement_tickets enable row level security;
create policy entitlement_tickets_owner_select on entitlement_tickets
  for select using (auth.uid() = user_id);

-- 8. E2EE 4G/5G Cloud Relay sessions
create table relay_sessions (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid not null references hosts(id) on delete cascade,
  client_device_id uuid not null references client_devices(id) on delete cascade,
  region text not null default 'sin',
  transport text not null default 'ws'
    check (transport in ('ws', 'udp')),
  status text not null default 'pending'
    check (status in ('pending', 'active', 'closed')),
  started_at timestamptz not null default now(),
  ended_at timestamptz,
  created_at timestamptz not null default now()
);
create index idx_relay_sessions_user_id on relay_sessions (user_id, created_at desc);
create index idx_relay_sessions_host_status on relay_sessions (host_id, status);
create index idx_relay_sessions_client_device on relay_sessions (client_device_id, status);

alter table relay_sessions enable row level security;
create policy relay_sessions_owner_select on relay_sessions
  for select using (auth.uid() = user_id);

-- 9. Virtual extended display profiles per Windows host
create table virtual_display_profiles (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid not null references hosts(id) on delete cascade,
  label text not null default 'Virtual Display 1',
  width integer not null check (width between 800 and 7680),
  height integer not null check (height between 600 and 4320),
  refresh_hz integer not null check (refresh_hz in (30, 60, 90, 120)),
  dpi_scale integer not null default 100 check (dpi_scale between 100 and 300),
  is_active boolean not null default false,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index idx_vdd_profiles_user_id on virtual_display_profiles (user_id);
create index idx_vdd_profiles_host_id on virtual_display_profiles (host_id);

alter table virtual_display_profiles enable row level security;
create policy vdd_profiles_owner_all on virtual_display_profiles
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 10. Multi-PC KVM mesh configuration (1 per user)
create table kvm_meshes (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null unique references profiles(id) on delete cascade,
  enabled boolean not null default false,
  clipboard_sync_enabled boolean not null default true,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index idx_kvm_meshes_user_id on kvm_meshes (user_id);

alter table kvm_meshes enable row level security;
create policy kvm_meshes_owner_all on kvm_meshes
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 11. Multi-PC KVM screen-edge peer links
create table kvm_peer_links (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  mesh_id uuid not null references kvm_meshes(id) on delete cascade,
  source_host_id uuid not null references hosts(id) on delete cascade,
  target_host_id uuid not null references hosts(id) on delete cascade,
  edge text not null check (edge in ('top', 'right', 'bottom', 'left')),
  status text not null default 'active'
    check (status in ('pending', 'active', 'revoked')),
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now(),
  constraint chk_kvm_distinct_hosts check (source_host_id <> target_host_id),
  unique (source_host_id, edge)
);
create index idx_kvm_links_user_id on kvm_peer_links (user_id);
create index idx_kvm_links_mesh_id on kvm_peer_links (mesh_id);
create index idx_kvm_links_target_host on kvm_peer_links (target_host_id);

alter table kvm_peer_links enable row level security;
create policy kvm_peer_links_owner_all on kvm_peer_links
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 12. Security & billing audit events
create table audit_events (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid references hosts(id) on delete set null,
  client_device_id uuid references client_devices(id) on delete set null,
  event_type text not null,
  metadata jsonb not null default '{}',
  created_at timestamptz not null default now()
);
create index idx_audit_events_user_created on audit_events (user_id, created_at desc);
create index idx_audit_events_host_id on audit_events (host_id);
create index idx_audit_events_device_id on audit_events (client_device_id);

alter table audit_events enable row level security;
create policy audit_events_owner_select on audit_events
  for select using (auth.uid() = user_id);

-- 13. Synced multi-conversation chat metadata
create table conversations (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid references hosts(id) on delete set null,
  title text not null,
  is_pinned boolean not null default false,
  is_starred boolean not null default false,
  is_archived boolean not null default false,
  brain_source text not null default 'agent'
    check (brain_source in ('agent', 'api_byok')),
  last_message_at timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index idx_conversations_user_updated on conversations (user_id, is_pinned desc, updated_at desc);
create index idx_conversations_host_id on conversations (host_id);

alter table conversations enable row level security;
create policy conversations_owner_all on conversations
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 14. Synced conversation messages (voice/text/agent turns)
create table conversation_messages (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  conversation_id uuid not null references conversations(id) on delete cascade,
  role text not null check (role in ('user', 'assistant', 'system', 'tool')),
  content text not null default '',
  lang text not null default 'en',
  audio_duration_ms integer check (audio_duration_ms is null or audio_duration_ms >= 0),
  created_at timestamptz not null default now()
);
create index idx_conv_messages_user_id on conversation_messages (user_id);
create index idx_conv_messages_conv_created on conversation_messages (conversation_id, created_at asc);

alter table conversation_messages enable row level security;
create policy conv_messages_owner_all on conversation_messages
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 15. Local Personal Voice cloning slots (tier-capped: free=1, pro=2, premium=5, ultra=unlimited)
create table personal_voice_slots (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid references hosts(id) on delete set null,
  slot_name text not null,
  lang text not null default 'en'
    check (lang in ('en', 'vi', 'fr', 'de', 'ja', 'ko', 'zh')),
  embedding_sha256 text not null,
  raw_audio_deleted boolean not null default true check (raw_audio_deleted = true),
  is_active boolean not null default true,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index idx_voice_slots_user_id on personal_voice_slots (user_id);
create index idx_voice_slots_host_id on personal_voice_slots (host_id);

alter table personal_voice_slots enable row level security;
create policy voice_slots_owner_all on personal_voice_slots
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 16. Tier-bounded chunked file & video upload sessions
create table media_upload_sessions (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  conversation_id uuid references conversations(id) on delete set null,
  file_name text not null,
  mime_type text not null,
  total_bytes bigint not null check (total_bytes >= 0),
  chunk_count integer not null default 1 check (chunk_count >= 1),
  uploaded_chunks integer not null default 0 check (uploaded_chunks >= 0),
  sha256_hex text,
  status text not null default 'pending'
    check (status in ('pending', 'uploading', 'completed', 'aborted')),
  expires_at timestamptz not null,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index idx_media_uploads_user_created on media_upload_sessions (user_id, created_at desc);
create index idx_media_uploads_conv on media_upload_sessions (conversation_id);

alter table media_upload_sessions enable row level security;
create policy media_uploads_owner_all on media_upload_sessions
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);

-- 17. Multi-node visual AI workflow orchestration graphs
create table workflow_graphs (
  id uuid primary key default gen_random_uuid(),
  user_id uuid not null references profiles(id) on delete cascade,
  host_id uuid references hosts(id) on delete set null,
  name text not null,
  nodes_json jsonb not null default '[]',
  edges_json jsonb not null default '[]',
  status text not null default 'idle'
    check (status in ('idle', 'running', 'paused_gate', 'completed', 'failed', 'rolled_back')),
  last_run_at timestamptz,
  created_at timestamptz not null default now(),
  updated_at timestamptz not null default now()
);
create index idx_workflow_graphs_user_id on workflow_graphs (user_id);
create index idx_workflow_graphs_host_id on workflow_graphs (host_id);

alter table workflow_graphs enable row level security;
create policy workflow_graphs_owner_all on workflow_graphs
  for all using (auth.uid() = user_id) with check (auth.uid() = user_id);
