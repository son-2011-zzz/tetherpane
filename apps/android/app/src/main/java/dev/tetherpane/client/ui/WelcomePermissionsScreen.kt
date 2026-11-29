package dev.tetherpane.client.ui

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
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
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.CameraAlt
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.Computer
import androidx.compose.material.icons.rounded.Security
import androidx.compose.material.icons.rounded.Warning
import androidx.compose.material.icons.rounded.Wifi
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import dev.tetherpane.client.R
import dev.tetherpane.client.ui.theme.TetherPaneColors

private data class OnboardingSlide(
    val title: String,
    val subtitle: String,
    val icon: ImageVector,
)

/**
 * S07 — Android Welcome & Permissions
 * Onboarding pager + Camera, Local Network, and optional Audio permission cards + denied states.
 */
@Composable
fun WelcomePermissionsScreen(
    onContinue: () -> Unit,
) {
    val context = LocalContext.current
    val slides = remember {
        listOf(
            OnboardingSlide(
                title = "Local-First Remote Desktop",
                subtitle = "Hardware-accelerated H.264/HEVC streaming straight from your Windows PC over LAN with zero account required.",
                icon = Icons.Rounded.Computer,
            ),
            OnboardingSlide(
                title = "Virtual Extended Display",
                subtitle = "Spin up a crisp HiDPI virtual second monitor on Windows and control it with touch, 320ms hold-drag, or trackpad.",
                icon = Icons.Rounded.Wifi,
            ),
            OnboardingSlide(
                title = "End-to-End Encrypted Relay",
                subtitle = "Every frame is encrypted with X25519 + AES-256-GCM before leaving your PC—even across 4G/5G cloud relay.",
                icon = Icons.Rounded.Security,
            ),
        )
    }
    val pagerState = rememberPagerState(pageCount = { slides.size })

    var cameraGranted by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED,
        )
    }
    var cameraDenied by remember { mutableStateOf(false) }

    val localNetPermission = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        Manifest.permission.NEARBY_WIFI_DEVICES
    } else {
        null
    }
    var localNetGranted by remember {
        mutableStateOf(
            localNetPermission == null ||
                ContextCompat.checkSelfPermission(context, localNetPermission) ==
                PackageManager.PERMISSION_GRANTED,
        )
    }
    var localNetDenied by remember { mutableStateOf(false) }

    var audioGranted by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.RECORD_AUDIO) ==
                PackageManager.PERMISSION_GRANTED,
        )
    }
    var audioDenied by remember { mutableStateOf(false) }

    val cameraLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        cameraGranted = granted
        cameraDenied = !granted
    }

    val localNetLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        localNetGranted = granted
        localNetDenied = !granted
    }

    val audioLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { granted ->
        audioGranted = granted
        audioDenied = !granted
    }

    Scaffold(
        containerColor = TetherPaneColors.Background,
    ) { innerPadding ->
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding)
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 20.dp, vertical = 16.dp),
            verticalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            Text(
                text = stringResource(R.string.app_name),
                style = MaterialTheme.typography.headlineLarge,
                color = TetherPaneColors.Primary,
            )
            Text(
                text = stringResource(R.string.app_tagline),
                style = MaterialTheme.typography.bodyMedium,
                color = TetherPaneColors.TextSecondary,
            )

            // Onboarding Pager
            HorizontalPager(
                state = pagerState,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(172.dp),
            ) { page ->
                val slide = slides[page]
                Card(
                    modifier = Modifier.fillMaxSize(),
                    shape = RoundedCornerShape(18.dp),
                    colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
                    border = BorderStroke(1.dp, TetherPaneColors.Outline),
                ) {
                    Column(
                        modifier = Modifier
                            .fillMaxSize()
                            .padding(18.dp),
                        verticalArrangement = Arrangement.Center,
                    ) {
                        Icon(
                            imageVector = slide.icon,
                            contentDescription = slide.title,
                            tint = TetherPaneColors.Primary,
                            modifier = Modifier.size(34.dp),
                        )
                        Spacer(modifier = Modifier.height(10.dp))
                        Text(
                            text = slide.title,
                            style = MaterialTheme.typography.titleLarge,
                            color = TetherPaneColors.TextPrimary,
                        )
                        Spacer(modifier = Modifier.height(6.dp))
                        Text(
                            text = slide.subtitle,
                            style = MaterialTheme.typography.bodyMedium,
                            color = TetherPaneColors.TextSecondary,
                        )
                    }
                }
            }

            // Pager dots
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.Center,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                repeat(slides.size) { idx ->
                    val active = pagerState.currentPage == idx
                    Box(
                        modifier = Modifier
                            .padding(horizontal = 4.dp)
                            .size(if (active) 10.dp else 7.dp)
                            .clip(CircleShape)
                            .background(if (active) TetherPaneColors.Primary else TetherPaneColors.Outline),
                    )
                }
            }

            Text(
                text = "Permissions",
                style = MaterialTheme.typography.titleMedium,
                color = TetherPaneColors.TextPrimary,
            )

            PermissionCard(
                icon = Icons.Rounded.CameraAlt,
                title = stringResource(R.string.permission_camera_title),
                description = stringResource(R.string.permission_camera_desc),
                granted = cameraGranted,
                denied = cameraDenied,
                optional = false,
                onRequest = { cameraLauncher.launch(Manifest.permission.CAMERA) },
                onOpenSettings = { openAppSettings(context) },
            )

            PermissionCard(
                icon = Icons.Rounded.Wifi,
                title = stringResource(R.string.permission_network_title),
                description = stringResource(R.string.permission_network_desc),
                granted = localNetGranted,
                denied = localNetDenied,
                optional = false,
                onRequest = {
                    if (localNetPermission != null) {
                        localNetLauncher.launch(localNetPermission)
                    } else {
                        localNetGranted = true
                    }
                },
                onOpenSettings = { openAppSettings(context) },
            )

            PermissionCard(
                icon = Icons.AutoMirrored.Rounded.VolumeUp,
                title = stringResource(R.string.permission_audio_title),
                description = stringResource(R.string.permission_audio_desc),
                granted = audioGranted,
                denied = audioDenied,
                optional = true,
                onRequest = { audioLauncher.launch(Manifest.permission.RECORD_AUDIO) },
                onOpenSettings = { openAppSettings(context) },
            )

            Spacer(modifier = Modifier.height(8.dp))

            Button(
                onClick = onContinue,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(50.dp),
                shape = RoundedCornerShape(14.dp),
            ) {
                Text(stringResource(R.string.action_continue))
            }

            TextButton(
                onClick = onContinue,
                modifier = Modifier.align(Alignment.CenterHorizontally),
            ) {
                Text(
                    text = stringResource(R.string.action_skip),
                    color = TetherPaneColors.TextSecondary,
                )
            }
        }
    }
}

@Composable
private fun PermissionCard(
    icon: ImageVector,
    title: String,
    description: String,
    granted: Boolean,
    denied: Boolean,
    optional: Boolean,
    onRequest: () -> Unit,
    onOpenSettings: () -> Unit,
) {
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
        border = BorderStroke(
            width = 1.dp,
            color = when {
                granted -> TetherPaneColors.Success.copy(alpha = 0.5f)
                denied -> TetherPaneColors.Warning.copy(alpha = 0.6f)
                else -> TetherPaneColors.Outline
            },
        ),
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Icon(
                    imageVector = icon,
                    contentDescription = title,
                    tint = if (granted) TetherPaneColors.Success else TetherPaneColors.Primary,
                    modifier = Modifier.size(26.dp),
                )
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = if (optional) "$title · Optional" else title,
                        style = MaterialTheme.typography.titleMedium,
                        color = TetherPaneColors.TextPrimary,
                    )
                    Text(
                        text = description,
                        style = MaterialTheme.typography.bodyMedium,
                        color = TetherPaneColors.TextSecondary,
                    )
                }
                if (granted) {
                    Icon(
                        imageVector = Icons.Rounded.CheckCircle,
                        contentDescription = "Granted",
                        tint = TetherPaneColors.Success,
                    )
                } else {
                    OutlinedButton(onClick = onRequest) {
                        Text(stringResource(R.string.action_grant))
                    }
                }
            }
            if (denied && !granted) {
                Spacer(modifier = Modifier.height(8.dp))
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Warning,
                            contentDescription = "Permission denied",
                            tint = TetherPaneColors.Warning,
                            modifier = Modifier.size(16.dp),
                        )
                        Text(
                            text = "Permission denied. You can still use manual IP or grant it in Settings.",
                            style = MaterialTheme.typography.bodyMedium,
                            color = TetherPaneColors.Warning,
                        )
                    }
                    TextButton(onClick = onOpenSettings) {
                        Text(stringResource(R.string.action_open_settings))
                    }
                }
            }
        }
    }
}

private fun openAppSettings(context: android.content.Context) {
    val intent = Intent(
        Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
        Uri.fromParts("package", context.packageName, null),
    )
    intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    context.startActivity(intent)
}
