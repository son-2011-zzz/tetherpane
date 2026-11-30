package dev.tetherpane.client.ui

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
import androidx.compose.material.icons.rounded.Shield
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
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.tetherpane.client.R
import dev.tetherpane.client.data.PairedHostRecord
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.components.BadgeVariant
import dev.tetherpane.client.ui.components.ConfirmModal
import dev.tetherpane.client.ui.components.StatusBadge
import dev.tetherpane.client.ui.theme.TetherPaneColors

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsBillingScreen(
    viewModel: TetherPaneViewModel,
    onNavigateBack: () -> Unit,
) {
    val account by viewModel.account.collectAsState()
    val pairedHosts by viewModel.pairedHosts.collectAsState()

    var showSignOutModal by remember { mutableStateOf(false) }
    var hostPendingRevoke by remember { mutableStateOf<PairedHostRecord?>(null) }

    Scaffold(
        containerColor = TetherPaneColors.Background,
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.settings_title), style = MaterialTheme.typography.titleLarge) },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.ArrowBack,
                            contentDescription = stringResource(R.string.action_back),
                            tint = TetherPaneColors.TextPrimary,
                        )
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = TetherPaneColors.Surface,
                    titleContentColor = TetherPaneColors.TextPrimary,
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
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
                border = BorderStroke(1.dp, TetherPaneColors.TierUltra.copy(alpha = 0.6f)),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    StatusBadge(
                        label = stringResource(R.string.ultra_unlocked_badge),
                        variant = BadgeVariant.ONLINE_RELAY,
                    )
                    Text(
                        text = stringResource(R.string.ultra_capabilities_title),
                        style = MaterialTheme.typography.titleMedium,
                        color = TetherPaneColors.TextPrimary,
                    )
                    for (capability in listOf(
                        R.string.ultra_streaming,
                        R.string.ultra_displays,
                        R.string.ultra_kvm,
                        R.string.ultra_linked_pcs,
                        R.string.ultra_stylus,
                        R.string.ultra_relay,
                        R.string.ultra_device_lock,
                        R.string.ultra_voice_media,
                    )) {
                        Text(
                            text = stringResource(capability),
                            style = MaterialTheme.typography.bodyMedium,
                            color = TetherPaneColors.TextSecondary,
                        )
                    }
                }
            }

            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
                border = BorderStroke(1.dp, TetherPaneColors.Outline),
            ) {
                Column(
                    modifier = Modifier.padding(16.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(account.displayName, style = MaterialTheme.typography.titleLarge, color = TetherPaneColors.TextPrimary)
                    Text(
                        text = account.email ?: stringResource(R.string.settings_no_cloud_account),
                        style = MaterialTheme.typography.bodyMedium,
                        color = TetherPaneColors.TextSecondary,
                    )
                }
            }

            // Device Identity & Paired Host Security Status
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
                border = BorderStroke(1.dp, TetherPaneColors.Outline),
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
                            tint = TetherPaneColors.Secondary,
                        )
                        Text(
                            text = stringResource(R.string.settings_security_pairing),
                            style = MaterialTheme.typography.titleMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                    }
                    Text(
                        text = stringResource(R.string.settings_android_device, viewModel.deviceName, viewModel.deviceId),
                        style = MaterialTheme.typography.bodyMedium,
                        color = TetherPaneColors.TextSecondary,
                    )
                    Text(
                        text = stringResource(R.string.settings_fingerprint, viewModel.deviceKeyFingerprintShort),
                        style = MaterialTheme.typography.labelSmall,
                        color = TetherPaneColors.Primary,
                    )
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = stringResource(R.string.settings_device_lock),
                            style = MaterialTheme.typography.bodyMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                        StatusBadge(
                            label = stringResource(R.string.settings_device_lock_available),
                            variant = BadgeVariant.ONLINE_LAN,
                        )
                    }

                    if (pairedHosts.isNotEmpty()) {
                        Spacer(modifier = Modifier.height(4.dp))
                        Text(stringResource(R.string.settings_paired_hosts), style = MaterialTheme.typography.labelLarge, color = TetherPaneColors.TextPrimary)
                        pairedHosts.forEach { host ->
                            Row(
                                modifier = Modifier.fillMaxWidth(),
                                horizontalArrangement = Arrangement.SpaceBetween,
                                verticalAlignment = Alignment.CenterVertically,
                            ) {
                                Column(modifier = Modifier.weight(1f)) {
                                    Text(host.hostName, style = MaterialTheme.typography.bodyLarge, color = TetherPaneColors.TextPrimary)
                                    Text(host.lanBaseHttpUrl, style = MaterialTheme.typography.labelSmall, color = TetherPaneColors.TextSecondary)
                                }
                                OutlinedButton(onClick = { hostPendingRevoke = host }) {
                                    Text(stringResource(R.string.action_revoke), color = TetherPaneColors.Error)
                                }
                            }
                        }
                    }
                }
            }

            if (account.signedIn) {
                OutlinedButton(
                    onClick = { showSignOutModal = true },
                    modifier = Modifier.fillMaxWidth(),
                    border = BorderStroke(1.dp, TetherPaneColors.Error.copy(alpha = 0.6f)),
                ) {
                    Icon(
                        imageVector = Icons.AutoMirrored.Rounded.Logout,
                        contentDescription = null,
                        tint = TetherPaneColors.Error,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(modifier = Modifier.size(8.dp))
                    Text(stringResource(R.string.action_sign_out), color = TetherPaneColors.Error)
                }
            }

            Spacer(modifier = Modifier.height(12.dp))
        }
    }

    if (showSignOutModal) {
        ConfirmModal(
            title = stringResource(R.string.settings_signout_title),
            body = stringResource(R.string.settings_signout_body),
            confirmLabel = stringResource(R.string.action_sign_out),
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
            title = stringResource(R.string.settings_revoke_title),
            body = stringResource(R.string.settings_revoke_body, record.hostName),
            confirmLabel = stringResource(R.string.action_revoke),
            isDanger = true,
            onConfirm = {
                hostPendingRevoke = null
                viewModel.revokePairedHost(record)
            },
            onDismiss = { hostPendingRevoke = null },
        )
    }
}
