package dev.tetherpane.client

import android.graphics.SurfaceTexture
import android.os.Bundle
import android.view.Surface
import android.view.TextureView
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Chat
import androidx.compose.material.icons.automirrored.filled.ScreenShare
import androidx.compose.material.icons.filled.AccountTree
import androidx.compose.material.icons.filled.Dashboard
import androidx.compose.material.icons.filled.Mic
import androidx.compose.material.icons.filled.QrCodeScanner
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material.icons.filled.SportsEsports
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import dev.tetherpane.client.core.ConnectionState
import dev.tetherpane.client.core.MediaCodecVideoDecoder
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.ChatMediaHubScreen
import dev.tetherpane.client.v2.EnhancedScreenViewer
import dev.tetherpane.client.v2.LatencyPingPill
import dev.tetherpane.client.v2.MobileAcpArenaScreen
import dev.tetherpane.client.v2.MobileGitRadarScreen
import dev.tetherpane.client.v2.MobileTelemetryDeckScreen
import dev.tetherpane.client.v2.ObsidianBackground
import dev.tetherpane.client.v2.ObsidianColors
import dev.tetherpane.client.v2.buildDiffReviewPrompt
import kotlinx.coroutines.delay

/** AMOLED Obsidian base (`0xFF070A12`) shared by the system bars and the shell. */
private const val OBSIDIAN_ARGB = 0xFF070A12.toInt()
private val FrostedBar = Color(0xD90F172A)
private const val TELEMETRY_REFRESH_MS = 5_000L

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(OBSIDIAN_ARGB),
            navigationBarStyle = SystemBarStyle.dark(OBSIDIAN_ARGB),
        )
        setContent {
            TetherPaneApp()
        }
    }
}

/** The five bottom-navigation tabs of the paired-PC shell. */
enum class MainTab(val vi: String, val en: String, val icon: ImageVector) {
    DECK("Deck HUD", "Deck HUD", Icons.Filled.Dashboard),
    ARENA("Arena & ACP", "Arena & ACP", Icons.Filled.SportsEsports),
    CHAT("Chat", "Chat", Icons.AutoMirrored.Filled.Chat),
    RADAR("Git Radar", "Git Radar", Icons.Filled.AccountTree),
    VIEWER("Viewer", "Viewer", Icons.AutoMirrored.Filled.ScreenShare),
}

private fun shellText(language: String, vi: String, en: String): String =
    if (language.startsWith("en", ignoreCase = true)) en else vi

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun TetherPaneMainShell(
    viewModel: TetherPaneViewModel,
    selectedTab: MainTab,
    onSelectTab: (MainTab) -> Unit,
    onOpenHosts: () -> Unit,
    onOpenVoice: () -> Unit,
    onOpenSettings: () -> Unit,
) {
    val hub = viewModel.v2Hub
    val telemetry by hub.telemetry.collectAsState()
    val radar by hub.radar.collectAsState()
    val arena by hub.arena.collectAsState()
    val preload by hub.acpPreload.collectAsState()
    val pairedHosts by viewModel.pairedHosts.collectAsState()
    val connection by viewModel.connectionState.collectAsState()
    val rttMs by viewModel.lastRttMs.collectAsState()
    val liveFps by viewModel.liveFps.collectAsState()
    val appContext = LocalContext.current.applicationContext
    val locales = LocalConfiguration.current.locales
    val language = if (locales.size() == 0) "vi" else locales[0].language.ifBlank { "vi" }
    var viewerFullscreen by rememberSaveable { mutableStateOf(false) }

    val streaming = connection is ConnectionState.Connected
    val pairingKey = pairedHosts.map { it.peerTicket } to streaming

    // Initial load of catalog, templates, Git radar and telemetry whenever pairing changes.
    LaunchedEffect(pairingKey) {
        hub.refreshAll()
    }
    // Periodic telemetry + ping while the Deck HUD is on screen.
    LaunchedEffect(pairingKey, selectedTab == MainTab.DECK) {
        if (selectedTab != MainTab.DECK || !hub.isPaired()) return@LaunchedEffect
        while (true) {
            delay(TELEMETRY_REFRESH_MS)
            hub.refreshTelemetry()
        }
    }

    val hideBars = selectedTab == MainTab.VIEWER && viewerFullscreen && streaming
    ObsidianBackground {
        Scaffold(
            containerColor = Color.Transparent,
            topBar = {
                if (!hideBars) {
                    ShellTopBar(
                        language = language,
                        paired = hub.isPaired(),
                        connected = telemetry.isConnected,
                        pingMs = telemetry.pingMs,
                        pressure = telemetry.pressure,
                        onOpenHosts = onOpenHosts,
                        onOpenVoice = onOpenVoice,
                        onOpenSettings = onOpenSettings,
                    )
                }
            },
            bottomBar = {
                if (!hideBars) ShellBottomBar(language, selectedTab, onSelectTab)
            },
        ) { inner ->
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(inner)
                    .consumeWindowInsets(inner),
            ) {
                when (selectedTab) {
                    MainTab.DECK -> MobileTelemetryDeckScreen(
                        state = telemetry,
                        language = language,
                        onRefresh = { hub.refreshTelemetry() },
                        onQuickAction = { hub.quickAction(it) },
                        onNavigateToArena = { onSelectTab(MainTab.ARENA) },
                        onNavigateToRadar = { onSelectTab(MainTab.RADAR) },
                        onNavigateToViewer = { onSelectTab(MainTab.VIEWER) },
                    )
                    MainTab.ARENA -> MobileAcpArenaScreen(
                        catalogModels = arena.models,
                        installedTargets = arena.targets,
                        templates = arena.templates,
                        arenaRunning = arena.arenaRunning,
                        acpRunning = arena.acpRunning,
                        lastArenaRun = arena.lastArenaRun,
                        lastAcpSummary = arena.lastAcpSummary,
                        lastError = arena.lastError,
                        initialMode = if (preload != null) "acp" else "arena",
                        language = language,
                        preloadPrompt = preload?.second,
                        preloadKey = preload?.first ?: 0,
                        onRefreshCatalog = { hub.refreshCatalog() },
                        onRunArena = { prompt, contestants, judge -> hub.runArena(prompt, contestants, judge) },
                        onRunAcp = { prompt, templateId, agent, model -> hub.runAcp(prompt, templateId, agent, model) },
                    )
                    MainTab.CHAT -> ChatMediaHubScreen(
                        viewModel = viewModel,
                        onNavigateBack = { onSelectTab(MainTab.DECK) },
                    )
                    MainTab.RADAR -> MobileGitRadarScreen(
                        state = radar,
                        language = language,
                        onRefresh = { hub.refreshRadar() },
                        onReviewDiffWithAi = { diff ->
                            viewModel.sendChatMessage(buildDiffReviewPrompt(diff, radar, language))
                            onSelectTab(MainTab.CHAT)
                        },
                        onOpenDiffInAcp = { diff ->
                            hub.preloadAcp(buildDiffReviewPrompt(diff, radar, language))
                            onSelectTab(MainTab.ARENA)
                        },
                    )
                    MainTab.VIEWER -> {
                        val negotiated = (connection as? ConnectionState.Connected)?.negotiated
                        if (negotiated == null) {
                            ViewerConnectPrompt(language, onOpenHosts)
                        } else {
                            EnhancedScreenViewer(
                                frameBitmap = null,
                                fps = liveFps.toFloat(),
                                pingMs = rttMs ?: telemetry.pingMs,
                                remoteWidth = negotiated.w,
                                remoteHeight = negotiated.h,
                                language = language,
                                onTapRemote = { x, y -> viewModel.sendViewerClick(x, y, "left") },
                                onRightClickRemote = { x, y -> viewModel.sendViewerClick(x, y, "right") },
                                onScrollRemote = { dx, dy -> viewModel.sendViewerScroll(dx, dy) },
                                onSendText = { viewModel.sendUtf8TextInput(it) },
                                onSaveSnapshot = {
                                    hub.quickAction("capture_snapshot") { message ->
                                        Toast.makeText(appContext, message, Toast.LENGTH_LONG).show()
                                    }
                                },
                                onToggleFullscreen = { viewerFullscreen = !viewerFullscreen },
                                liveSurface = {
                                    LiveDecoderTexture(viewModel.videoDecoder, negotiated.w, negotiated.h)
                                },
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ShellTopBar(
    language: String,
    paired: Boolean,
    connected: Boolean,
    pingMs: Long?,
    pressure: String,
    onOpenHosts: () -> Unit,
    onOpenVoice: () -> Unit,
    onOpenSettings: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(FrostedBar)
            .statusBarsPadding()
            .padding(start = 16.dp, end = 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            Modifier
                .size(9.dp)
                .clip(CircleShape)
                .background(if (connected) ObsidianColors.EmeraldOk else ObsidianColors.TextMuted),
        )
        Spacer(Modifier.width(10.dp))
        Column(Modifier.weight(1f)) {
            Text("TetherPane", color = ObsidianColors.TextPrimary, fontSize = 17.sp, fontWeight = FontWeight.Bold)
            Text(
                text = when {
                    !paired -> shellText(language, "Chưa ghép nối PC", "No PC paired")
                    connected -> shellText(language, "Đã kết nối PC", "PC connected")
                    else -> shellText(language, "Đang chờ PC phản hồi", "Waiting for the PC")
                },
                color = ObsidianColors.TextMuted,
                fontSize = 11.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (connected) LatencyPingPill(pingMs = pingMs, pressure = pressure, language = language)
        IconButton(onClick = onOpenHosts) {
            Icon(Icons.Filled.QrCodeScanner, shellText(language, "Ghép nối PC", "Pair PC"), tint = ObsidianColors.CyanAccent)
        }
        IconButton(onClick = onOpenVoice) {
            Icon(Icons.Filled.Mic, shellText(language, "Giọng nói", "Voice"), tint = ObsidianColors.AmberPrimary)
        }
        IconButton(onClick = onOpenSettings) {
            Icon(Icons.Filled.Settings, shellText(language, "Cài đặt", "Settings"), tint = ObsidianColors.TextMuted)
        }
    }
}

@Composable
private fun ShellBottomBar(language: String, selected: MainTab, onSelect: (MainTab) -> Unit) {
    NavigationBar(containerColor = FrostedBar, tonalElevation = 0.dp) {
        MainTab.entries.forEach { tab ->
            val label = shellText(language, tab.vi, tab.en)
            NavigationBarItem(
                selected = tab == selected,
                onClick = { onSelect(tab) },
                icon = { Icon(tab.icon, contentDescription = label) },
                label = { Text(label, fontSize = 10.sp, maxLines = 1, overflow = TextOverflow.Ellipsis) },
                colors = NavigationBarItemDefaults.colors(
                    selectedIconColor = ObsidianColors.AmberPrimary,
                    selectedTextColor = ObsidianColors.AmberPrimary,
                    indicatorColor = ObsidianColors.AmberPrimary.copy(alpha = 0.16f),
                    unselectedIconColor = ObsidianColors.TextMuted,
                    unselectedTextColor = ObsidianColors.TextMuted,
                ),
            )
        }
    }
}

@Composable
private fun ViewerConnectPrompt(language: String, onOpenHosts: () -> Unit) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(32.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Icon(Icons.AutoMirrored.Filled.ScreenShare, contentDescription = null, tint = ObsidianColors.CyanAccent, modifier = Modifier.size(48.dp))
        Spacer(Modifier.height(14.dp))
        Text(
            shellText(language, "Chưa có luồng màn hình PC", "No PC screen stream yet"),
            color = ObsidianColors.TextPrimary,
            fontSize = 17.sp,
            fontWeight = FontWeight.SemiBold,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            shellText(
                language,
                "Kết nối tới PC qua LAN hoặc Relay để xem và điều khiển màn hình.",
                "Connect to your PC over LAN or Relay to view and control its screen.",
            ),
            color = ObsidianColors.TextMuted,
            fontSize = 13.sp,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(18.dp))
        Button(
            onClick = onOpenHosts,
            colors = ButtonDefaults.buttonColors(containerColor = ObsidianColors.AmberPrimary, contentColor = Color.Black),
        ) {
            Text(shellText(language, "Kết nối PC", "Connect PC"), fontWeight = FontWeight.SemiBold)
        }
    }
}

/**
 * Hardware-decoded stream rendered into a TextureView, which (unlike SurfaceView) honours the
 * viewer's Compose zoom/pan transform.
 */
@Composable
private fun LiveDecoderTexture(decoder: MediaCodecVideoDecoder, width: Int, height: Int) {
    AndroidView(
        modifier = Modifier.fillMaxSize(),
        factory = { ctx ->
            TextureView(ctx).apply {
                surfaceTextureListener = object : TextureView.SurfaceTextureListener {
                    private var surface: Surface? = null

                    override fun onSurfaceTextureAvailable(texture: SurfaceTexture, w: Int, h: Int) {
                        val next = Surface(texture)
                        surface = next
                        decoder.attachSurface(next, width, height)
                    }

                    override fun onSurfaceTextureSizeChanged(texture: SurfaceTexture, w: Int, h: Int) = Unit

                    override fun onSurfaceTextureDestroyed(texture: SurfaceTexture): Boolean {
                        decoder.attachSurface(null, 0, 0)
                        surface?.release()
                        surface = null
                        return true
                    }

                    override fun onSurfaceTextureUpdated(texture: SurfaceTexture) = Unit
                }
            }
        },
    )
}
