package dev.stagedesk.client.ui

import android.app.Activity
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.Logout
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import dev.stagedesk.client.core.BillingManager
import dev.stagedesk.client.core.SubscriptionTier
import dev.stagedesk.client.core.TierCapabilities
import dev.stagedesk.client.data.PairedHostRecord
import dev.stagedesk.client.data.StageDeskViewModel
import dev.stagedesk.client.ui.components.BadgeVariant
import dev.stagedesk.client.ui.components.ConfirmModal
import dev.stagedesk.client.ui.components.StatusBadge
import dev.stagedesk.client.ui.components.TierLockChip
import dev.stagedesk.client.ui.theme.StageDeskColors

/**
 * S12 — Android Settings & Plan Upgrade
 * - Linked account summary
 * - Paired host security status (Ed25519 fingerprint, Device Lock, revoke)
 * - Google Play Billing Pro ($4.99/mo) & Premium ($9.99/mo) upgrade cards
 * - Ultra ($19.90/mo) web billing portal redirect
 * - Sign out confirmation
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsBillingScreen(
    viewModel: StageDeskViewModel,
    onNavigateBack: () -> Unit,
) {
    val context = LocalContext.current
    val activity = context as? Activity
    val account by viewModel.account.collectAsState()
    val pairedHosts by viewModel.pairedHosts.collectAsState()
    val billingState by viewModel.billingState.collectAsState()
    val activeSpec = TierCapabilities.specFor(account.tier)

    var showSignOutModal by remember { mutableStateOf(false) }
    var hostPendingRevoke by remember { mutableStateOf<PairedHostRecord?>(null) }

    LaunchedEffect(Unit) {
        viewModel.startBilling()
    }

    Scaffold(
        containerColor = StageDeskColors.Background,
        topBar = {
            TopAppBar(
                title = { Text("Settings & Plan", style = MaterialTheme.typography.titleLarge) },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.ArrowBack,
                            contentDescription = "Back",
                            tint = StageDeskColors.TextPrimary,
                        )
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = StageDeskColors.Surface,
                    titleContentColor = StageDeskColors.TextPrimary,
                ),
            )
        },
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 16.dp, vertical = 14.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            // 1. Linked Account Summary
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = StageDeskColors.Surface),
                border = BorderStroke(1.dp, StageDeskColors.Outline),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Column {
                            Text(account.displayName, style = MaterialTheme.typography.titleLarge, color = StageDeskColors.TextPrimary)
                            Text(
                                text = account.email ?: "No cloud account linked (LAN-only free mode)",
                                style = MaterialTheme.typography.bodyMedium,
                                color = StageDeskColors.TextSecondary,
                            )
                        }
                        StatusBadge(
                            label = account.tier.displayName.uppercase(),
                            variant = if (account.tier == SubscriptionTier.FREE) BadgeVariant.OFFLINE else BadgeVariant.ONLINE_RELAY,
                        )
                    }
                    Spacer(modifier = Modifier.height(4.dp))
                    Text(
                        text = "Active caps: up to ${activeSpec.maxWidth}×${activeSpec.maxHeight} @ ${activeSpec.maxFps}fps · ${activeSpec.maxLinkedPcs} linked PC(s) · Relay ${if (activeSpec.allowCloudRelay) "ON" else "OFF"}",
                        style = MaterialTheme.typography.labelSmall,
                        color = StageDeskColors.TextSecondary,
                    )
                }
            }

            // 2. Device Identity & Paired Host Security Status
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = StageDeskColors.Surface),
                border = BorderStroke(1.dp, StageDeskColors.Outline),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Shield,
                            contentDescription = null,
                            tint = StageDeskColors.Secondary,
                        )
                        Text(
                            text = "Device Security & Pairing",
                            style = MaterialTheme.typography.titleMedium,
                            color = StageDeskColors.TextPrimary,
                        )
                    }
                    Text(
                        text = "Android Device: ${viewModel.deviceName} (${viewModel.deviceId})",
                        style = MaterialTheme.typography.bodyMedium,
                        color = StageDeskColors.TextSecondary,
                    )
                    Text(
                        text = "Ed25519 Fingerprint: ${viewModel.deviceKeyFingerprintShort}",
                        style = MaterialTheme.typography.labelSmall,
                        color = StageDeskColors.Primary,
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = "Device Lock:",
                            style = MaterialTheme.typography.bodyMedium,
                            color = StageDeskColors.TextPrimary,
                        )
                        if (activeSpec.allowDeviceLock) {
                            StatusBadge(label = "HARDWARE KEY READY", variant = BadgeVariant.ONLINE_LAN)
                        } else {
                            TierLockChip(requiredTier = SubscriptionTier.PREMIUM)
                        }
                    }

                    if (pairedHosts.isNotEmpty()) {
                        Spacer(modifier = Modifier.height(4.dp))
                        Text("Paired Local Hosts", style = MaterialTheme.typography.labelLarge, color = StageDeskColors.TextPrimary)
                        pairedHosts.forEach { host ->
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(host.hostName, style = MaterialTheme.typography.bodyLarge, color = StageDeskColors.TextPrimary)
                                    Text(host.lanBaseHttpUrl, style = MaterialTheme.typography.labelSmall, color = StageDeskColors.TextSecondary)
                                }
                                OutlinedButton(onClick = { hostPendingRevoke = host }) {
                                    Text("Revoke", color = StageDeskColors.Error)
                                }
                            }
                        }
                    }
                }
            }

            // 3. Google Play Upgrade Plans (Pro & Premium) + Ultra Web Portal Redirect
            Text(
                text = "Subscription Plans",
                style = MaterialTheme.typography.titleLarge,
                color = StageDeskColors.TextPrimary,
            )

            billingState.statusMessage?.let { msg ->
                StatusBadge(label = msg, variant = BadgeVariant.ONLINE_LAN)
            }
            billingState.errorMessage?.let { err ->
                StatusBadge(label = err, variant = BadgeVariant.ERROR)
            }

            // Pro Plan Card (Google Play IAP)
            PlanUpgradeCard(
                tier = SubscriptionTier.PRO,
                priceLabel = billingState.proProductPrice,
                highlights = "2K 60fps streaming · 4G/5G E2EE Cloud Relay · 2 linked PCs · 2-PC same-OS KVM",
                isCurrent = account.tier == SubscriptionTier.PRO,
                ctaLabel = "Upgrade via Google Play",
                onAction = {
                    if (activity != null) {
                        viewModel.launchPlayPurchase(activity, BillingManager.PRODUCT_PRO_MONTHLY)
                    }
                },
            )

            // Premium Plan Card (Google Play IAP)
            PlanUpgradeCard(
                tier = SubscriptionTier.PREMIUM,
                priceLabel = billingState.premiumProductPrice,
                highlights = "4K 60fps streaming · Hardware Device Lock & 403 revocation · 5 linked PCs · Priority relay",
                isCurrent = account.tier == SubscriptionTier.PREMIUM,
                ctaLabel = "Upgrade via Google Play",
                onAction = {
                    if (activity != null) {
                        viewModel.launchPlayPurchase(activity, BillingManager.PRODUCT_PREMIUM_MONTHLY)
                    }
                },
            )

            // Ultra Plan Card (Web Portal Redirect)
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = StageDeskColors.Surface),
                border = BorderStroke(1.dp, StageDeskColors.TierUltra.copy(alpha = 0.6f)),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("Ultra", style = MaterialTheme.typography.titleLarge, color = StageDeskColors.TierUltra)
                        Text(SubscriptionTier.ULTRA.monthlyPriceLabel, style = MaterialTheme.typography.titleMedium, color = StageDeskColors.TextPrimary)
                    }
                    Text(
                        text = "4K 120fps with 4:4:4 chroma · Wacom/Stylus pressure & tilt · 10 linked PCs · 4-edge multi-PC KVM",
                        style = MaterialTheme.typography.bodyMedium,
                        color = StageDeskColors.TextSecondary,
                    )
                    OutlinedButton(
                        onClick = {
                            val intent = Intent(Intent.ACTION_VIEW, Uri.parse(BillingManager.ULTRA_WEB_PORTAL_URL))
                            context.startActivity(intent)
                        },
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Text("Manage Ultra on Web Portal", color = StageDeskColors.TierUltra)
                        Spacer(modifier = Modifier.size(6.dp))
                        Icon(
                            imageVector = Icons.Rounded.OpenInNew,
                            contentDescription = "Open web portal",
                            tint = StageDeskColors.TierUltra,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            }

            // 4. Sign Out
            if (account.signedIn) {
                OutlinedButton(
                    onClick = { showSignOutModal = true },
                    modifier = Modifier.fillMaxWidth(),
                    border = BorderStroke(1.dp, StageDeskColors.Error.copy(alpha = 0.6f)),
                ) {
                    Icon(
                        imageVector = Icons.AutoMirrored.Rounded.Logout,
                        contentDescription = null,
                        tint = StageDeskColors.Error,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(modifier = Modifier.size(8.dp))
                    Text("Sign Out", color = StageDeskColors.Error)
                }
            }

            Spacer(modifier = Modifier.height(12.dp))
        }
    }

    if (showSignOutModal) {
        ConfirmModal(
            title = "Sign Out of StageDesk?",
            body = "Cloud relay sync and linked PCs will be cleared from this device. LAN QR pairing remains available.",
            confirmLabel = "Sign Out",
            isDanger = true,
            onConfirm = {
                showSignOutModal = false
                viewModel.signOut()
            },
            onDismiss = { showSignOutModal = false },
        )
    }

    hostPendingRevoke?.let { record ->
        ConfirmModal(
            title = "Revoke Paired Host?",
            body = "Remove local pairing credentials for ${record.hostName}? You will need to scan a fresh QR code to reconnect.",
            confirmLabel = "Revoke",
            isDanger = true,
            onConfirm = {
                hostPendingRevoke = null
                viewModel.revokePairedHost(record)
            },
            onDismiss = { hostPendingRevoke = null },
        )
    }
}

@Composable
private fun PlanUpgradeCard(
    tier: SubscriptionTier,
    priceLabel: String,
    highlights: String,
    isCurrent: Boolean,
    ctaLabel: String,
    onAction: () -> Unit,
) {
    val accent = when (tier) {
        SubscriptionTier.PRO -> StageDeskColors.TierPro
        SubscriptionTier.PREMIUM -> StageDeskColors.TierPremium
        else -> StageDeskColors.Primary
    }
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = StageDeskColors.Surface),
        border = BorderStroke(if (isCurrent) 1.5.dp else 1.dp, if (isCurrent) accent else StageDeskColors.Outline),
    ) {
        Column(
            modifier = Modifier.padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(tier.displayName, style = MaterialTheme.typography.titleLarge, color = accent)
                Text(priceLabel, style = MaterialTheme.typography.titleMedium, color = StageDeskColors.TextPrimary)
            }
            Text(highlights, style = MaterialTheme.typography.bodyMedium, color = StageDeskColors.TextSecondary)
            Button(
                onClick = onAction,
                enabled = !isCurrent,
                modifier = Modifier.fillMaxWidth(),
            ) {
                Text(if (isCurrent) "Current Plan" else ctaLabel)
            }
        }
    }
}
