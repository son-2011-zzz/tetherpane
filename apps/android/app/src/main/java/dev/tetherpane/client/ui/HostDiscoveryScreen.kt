package dev.tetherpane.client.ui

import android.Manifest
import android.content.pm.PackageManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.Chat
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Cloud
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.QrCodeScanner
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.compose.LocalLifecycleOwner
import dev.tetherpane.client.core.GatedFeature
import dev.tetherpane.client.core.QrCodeAnalyzer
import dev.tetherpane.client.core.SubscriptionTier
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.core.WireProtocol
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.components.BadgeVariant
import dev.tetherpane.client.ui.components.StatusBadge
import dev.tetherpane.client.ui.components.TierGateBanner
import dev.tetherpane.client.ui.theme.TetherPaneColors
import java.util.concurrent.Executors

/**
 * S08 — Android Host Discovery & QR Scanner
 * - Auto-discovered LAN hosts (mDNS/NSD and UDP)
 * - CameraX + ZXing QR scanner redeeming POST /local/v1/pairing/redeem
 * - Cloud-synced PCs list for 4G/5G E2EE Relay
 * - Manual LAN IP fallback dialog
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun HostDiscoveryScreen(
    viewModel: TetherPaneViewModel,
    onOpenStream: (hostId: String) -> Unit,
    onOpenVoiceStudio: () -> Unit = {},
    onOpenChatHub: () -> Unit = {},
    onOpenSettings: () -> Unit,
) {
    val context = LocalContext.current
    val discoveredLanHosts by viewModel.discoveredLanHosts.collectAsState()
    val isScanningLan by viewModel.isScanningLan.collectAsState()
    val pairedHosts by viewModel.pairedHosts.collectAsState()
    val cloudHosts by viewModel.cloudHosts.collectAsState()
    val account by viewModel.account.collectAsState()
    val pairingStatus by viewModel.pairingStatus.collectAsState()
    val pairingError by viewModel.pairingError.collectAsState()

    var showQrScanner by remember { mutableStateOf(false) }
    var showManualDialog by remember { mutableStateOf(false) }
    var cameraPermissionGranted by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED,
        )
    }

    val cameraPermissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        cameraPermissionGranted = granted
        if (granted) showQrScanner = true
    }

    DisposableEffect(Unit) {
        viewModel.startLanDiscovery()
        onDispose { viewModel.stopLanDiscovery() }
    }

    Scaffold(
        containerColor = TetherPaneColors.Background,
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text("TetherPane Hosts", style = MaterialTheme.typography.titleLarge)
                        Text(
                            text = "${account.tier.displayName} · ${account.displayName}",
                            style = MaterialTheme.typography.labelSmall,
                            color = TetherPaneColors.TextSecondary,
                        )
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = TetherPaneColors.Surface,
                    titleContentColor = TetherPaneColors.TextPrimary,
                ),
                actions = {
                    IconButton(onClick = onOpenVoiceStudio) {
                        Icon(
                            imageVector = Icons.Rounded.Mic,
                            contentDescription = "Voice Studio",
                            tint = TetherPaneColors.Secondary,
                        )
                    }
                    IconButton(onClick = onOpenChatHub) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.Chat,
                            contentDescription = "Chat and Media Hub",
                            tint = TetherPaneColors.Primary,
                        )
                    }
                    IconButton(onClick = { viewModel.startLanDiscovery() }) {
                        Icon(
                            imageVector = Icons.Rounded.Refresh,
                            contentDescription = "Rescan LAN",
                            tint = TetherPaneColors.Primary,
                        )
                    }
                    IconButton(onClick = onOpenSettings) {
                        Icon(
                            imageVector = Icons.Rounded.Settings,
                            contentDescription = "Settings and Billing",
                            tint = TetherPaneColors.TextPrimary,
                        )
                    }
                },
            )
        },
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
        ) {
            LazyColumn(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                // Primary Pairing CTAs: Scan QR + Manual LAN IP
                item {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Button(
                            onClick = {
                                viewModel.clearPairingMessages()
                                if (cameraPermissionGranted) {
                                    showQrScanner = true
                                } else {
                                    cameraPermissionLauncher.launch(Manifest.permission.CAMERA)
                                }
                            },
                            modifier = Modifier
                                .weight(1f)
                                .height(48.dp),
                            shape = RoundedCornerShape(12.dp),
                        ) {
                            Icon(Icons.Rounded.QrCodeScanner, contentDescription = null)
                            Spacer(modifier = Modifier.size(8.dp))
                            Text("Scan Host QR")
                        }
                        OutlinedButton(
                            onClick = { showManualDialog = true },
                            modifier = Modifier.height(48.dp),
                            shape = RoundedCornerShape(12.dp),
                        ) {
                            Icon(Icons.Rounded.Add, contentDescription = null)
                            Spacer(modifier = Modifier.size(6.dp))
                            Text("Manual IP")
                        }
                    }
                }

                // Pairing feedback banners
                if (pairingStatus != null) {
                    item {
                        StatusBadge(label = pairingStatus!!, variant = BadgeVariant.ONLINE_LAN)
                    }
                }
                if (pairingError != null) {
                    item {
                        StatusBadge(label = pairingError!!, variant = BadgeVariant.ERROR)
                    }
                }

                // Paired Hosts section
                if (pairedHosts.isNotEmpty()) {
                    item {
                        Text(
                            text = "Paired Windows Hosts",
                            style = MaterialTheme.typography.titleMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                    }
                    items(pairedHosts, key = { it.hostId }) { record ->
                        HostCard(
                            title = record.hostName,
                            subtitle = record.lanBaseHttpUrl,
                            badgeText = "LAN PAIRED",
                            badgeVariant = BadgeVariant.ONLINE_LAN,
                            onConnect = {
                                val target = dev.tetherpane.client.core.HostConnectionTarget(
                                    hostId = record.hostId,
                                    hostName = record.hostName,
                                    lanBaseHttpUrl = record.lanBaseHttpUrl,
                                    peerTicket = record.peerTicket,
                                )
                                viewModel.connectToHost(target, preferRelay = false)
                                onOpenStream(record.hostId)
                            },
                        )
                    }
                }

                // Auto-discovered LAN hosts
                item {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Wifi,
                                contentDescription = null,
                                tint = TetherPaneColors.Secondary,
                                modifier = Modifier.size(18.dp),
                            )
                            Text(
                                text = "Local Network (LAN)",
                                style = MaterialTheme.typography.titleMedium,
                                color = TetherPaneColors.TextPrimary,
                            )
                        }
                        if (isScanningLan) {
                            CircularProgressIndicator(
                                modifier = Modifier.size(16.dp),
                                strokeWidth = 2.dp,
                                color = TetherPaneColors.Primary,
                            )
                        }
                    }
                }

                if (discoveredLanHosts.isEmpty()) {
                    item {
                        EmptySectionCard(
                            title = "Searching local Wi-Fi for TetherPane hosts…",
                            subtitle = "Ensure your Windows PC is running TetherPane on the same Wi-Fi, or tap Scan Host QR / Manual IP.",
                        )
                    }
                } else {
                    items(discoveredLanHosts, key = { it.baseHttpUrl }) { host ->
                        HostCard(
                            title = host.serviceName,
                            subtitle = "${host.hostAddress}:${host.port}",
                            badgeText = "ONLINE LAN",
                            badgeVariant = BadgeVariant.ONLINE_LAN,
                            onConnect = {
                                val target = viewModel.connectDiscoveredLanHost(host)
                                onOpenStream(target.hostId)
                            },
                        )
                    }
                }

                // Cloud-synced PCs for 4G/5G E2EE Relay
                item {
                    Spacer(modifier = Modifier.height(6.dp))
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Cloud,
                            contentDescription = null,
                            tint = TetherPaneColors.Primary,
                            modifier = Modifier.size(18.dp),
                        )
                        Text(
                            text = "Cloud Relay PCs (4G/5G E2EE)",
                            style = MaterialTheme.typography.titleMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                    }
                }

                if (!TierCapabilities.isAllowed(account.tier, GatedFeature.CLOUD_RELAY_4G_5G)) {
                    item {
                        TierGateBanner(
                            requiredTier = SubscriptionTier.PRO,
                            message = "Connect to your Windows PC from anywhere over 4G/5G with zero-knowledge X25519 + AES-256-GCM relay.",
                            onUpgradeClick = onOpenSettings,
                        )
                    }
                }

                if (cloudHosts.isEmpty()) {
                    item {
                        EmptySectionCard(
                            title = if (account.signedIn) "No cloud-linked Windows PCs yet" else "Sign in for 4G/5G Relay sync",
                            subtitle = "Link your Windows host in TetherPane Desktop Settings to see it here when away from home Wi-Fi.",
                        )
                    }
                } else {
                    items(cloudHosts, key = { it.hostId }) { entry ->
                        val relayAllowed = TierCapabilities.isAllowed(account.tier, GatedFeature.CLOUD_RELAY_4G_5G)
                        val variant = when {
                            !relayAllowed -> BadgeVariant.PLAN_LOCKED
                            entry.relayOnline -> BadgeVariant.ONLINE_RELAY
                            else -> BadgeVariant.OFFLINE
                        }
                        val label = when {
                            !relayAllowed -> "PRO RELAY"
                            entry.relayOnline -> "ONLINE RELAY"
                            else -> "OFFLINE"
                        }
                        HostCard(
                            title = entry.name,
                            subtitle = "${entry.monitorsCount} display(s) · E2EE Relay",
                            badgeText = label,
                            badgeVariant = variant,
                            onConnect = {
                                if (viewModel.connectCloudHost(entry)) {
                                    onOpenStream(entry.hostId)
                                } else {
                                    onOpenSettings()
                                }
                            },
                        )
                    }
                }
            }

            // CameraX + ZXing QR Scanner Overlay
            if (showQrScanner) {
                QrScannerOverlay(
                    onQrScanned = { rawText ->
                        showQrScanner = false
                        viewModel.redeemQrPayload(rawText) { target ->
                            viewModel.connectToHost(target, preferRelay = false)
                            onOpenStream(target.hostId)
                        }
                    },
                    onClose = { showQrScanner = false },
                )
            }
        }
    }

    if (showManualDialog) {
        ManualLanConnectDialog(
            onConnect = { ip, port, ticket ->
                showManualDialog = false
                val target = viewModel.connectManualLan(ip, port, ticket)
                onOpenStream(target.hostId)
            },
            onDismiss = { showManualDialog = false },
        )
    }
}

@Composable
private fun HostCard(
    title: String,
    subtitle: String,
    badgeText: String,
    badgeVariant: BadgeVariant,
    onConnect: () -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
        border = BorderStroke(1.dp, TetherPaneColors.Outline),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.Computer,
                contentDescription = null,
                tint = TetherPaneColors.Primary,
                modifier = Modifier.size(28.dp),
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(title, style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = TetherPaneColors.TextSecondary)
                Spacer(modifier = Modifier.height(6.dp))
                StatusBadge(label = badgeText, variant = badgeVariant)
            }
            Button(
                onClick = onConnect,
                shape = RoundedCornerShape(10.dp),
            ) {
                Text("Connect")
            }
        }
    }
}

@Composable
private fun EmptySectionCard(
    title: String,
    subtitle: String,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface.copy(alpha = 0.7f)),
        border = BorderStroke(1.dp, TetherPaneColors.Outline.copy(alpha = 0.6f)),
    ) {
        Column(modifier = Modifier.padding(16.dp)) {
            Text(title, style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
            Spacer(modifier = Modifier.height(4.dp))
            Text(subtitle, style = MaterialTheme.typography.bodyMedium, color = TetherPaneColors.TextSecondary)
        }
    }
}

@Composable
private fun QrScannerOverlay(
    onQrScanned: (String) -> Unit,
    onClose: () -> Unit,
) {
    val lifecycleOwner = LocalLifecycleOwner.current
    val cameraExecutor = remember { Executors.newSingleThreadExecutor() }
    var handled by remember { mutableStateOf(false) }

    DisposableEffect(Unit) {
        onDispose { cameraExecutor.shutdown() }
    }

    Surface(
        modifier = Modifier.fillMaxSize(),
        color = TetherPaneColors.Background,
    ) {
        Box(modifier = Modifier.fillMaxSize()) {
            AndroidView(
                modifier = Modifier.fillMaxSize(),
                factory = { ctx ->
                    val previewView = PreviewView(ctx)
                    val providerFuture = ProcessCameraProvider.getInstance(ctx)
                    providerFuture.addListener(
                        {
                            val cameraProvider = providerFuture.get()
                            val preview = Preview.Builder().build().also {
                                it.setSurfaceProvider(previewView.surfaceProvider)
                            }
                            val analysis = ImageAnalysis.Builder()
                                .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                                .build()
                                .also { analyzerUseCase ->
                                    analyzerUseCase.setAnalyzer(
                                        cameraExecutor,
                                        QrCodeAnalyzer { decoded ->
                                            if (!handled) {
                                                handled = true
                                                previewView.post { onQrScanned(decoded) }
                                            }
                                        },
                                    )
                                }
                            runCatching {
                                cameraProvider.unbindAll()
                                cameraProvider.bindToLifecycle(
                                    lifecycleOwner,
                                    CameraSelector.DEFAULT_BACK_CAMERA,
                                    preview,
                                    analysis,
                                )
                            }
                        },
                        ContextCompat.getMainExecutor(ctx),
                    )
                    previewView
                },
            )

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .align(Alignment.TopCenter)
                    .padding(16.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Surface(
                    shape = RoundedCornerShape(12.dp),
                    color = TetherPaneColors.Background.copy(alpha = 0.85f),
                ) {
                    Text(
                        text = "Point at Windows Host QR Code",
                        style = MaterialTheme.typography.titleMedium,
                        color = TetherPaneColors.TextPrimary,
                        modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                    )
                }
                Surface(
                    shape = RoundedCornerShape(999.dp),
                    color = TetherPaneColors.Background.copy(alpha = 0.85f),
                ) {
                    IconButton(onClick = onClose) {
                        Icon(Icons.Rounded.Close, contentDescription = "Close scanner", tint = TetherPaneColors.TextPrimary)
                    }
                }
            }
        }
    }
}

@Composable
private fun ManualLanConnectDialog(
    onConnect: (ip: String, port: Int, peerTicket: String) -> Unit,
    onDismiss: () -> Unit,
) {
    var ip by remember { mutableStateOf("192.168.1.100") }
    var portText by remember { mutableStateOf(WireProtocol.DEFAULT_HOST_PORT.toString()) }
    var peerTicket by remember { mutableStateOf("") }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = TetherPaneColors.Surface,
        title = { Text("Manual LAN Connection", color = TetherPaneColors.TextPrimary) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                OutlinedTextField(
                    value = ip,
                    onValueChange = { ip = it },
                    label = { Text("Host LAN IP") },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = portText,
                    onValueChange = { portText = it.filter(Char::isDigit) },
                    label = { Text("Port") },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = peerTicket,
                    onValueChange = { peerTicket = it },
                    label = { Text("Peer Ticket / Pairing Token (optional)") },
                    singleLine = true,
                )
            }
        },
        confirmButton = {
            Button(
                onClick = {
                    val port = portText.toIntOrNull() ?: WireProtocol.DEFAULT_HOST_PORT
                    onConnect(ip, port, peerTicket)
                },
                enabled = ip.isNotBlank(),
            ) {
                Text("Connect")
            }
        },
        dismissButton = {
            TextButton(onClick = onDismiss) {
                Text("Cancel")
            }
        },
    )
}
