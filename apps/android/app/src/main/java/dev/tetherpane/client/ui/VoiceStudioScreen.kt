package dev.tetherpane.client.ui

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Security
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import dev.tetherpane.client.core.TierCapabilities
import dev.tetherpane.client.core.VoiceChatBridgeClient
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.components.BadgeVariant
import dev.tetherpane.client.ui.components.StatusBadge
import dev.tetherpane.client.ui.components.TierGateBanner
import dev.tetherpane.client.ui.theme.TetherPaneColors

/**
 * S17 — Android Voice Studio (Local STT, 56-Voice Neural TTS across 7 Languages, Personal Voice Cloning)
 * - Calls /local/v1/voice/catalog, /local/v1/voice/speak, /local/v1/voice/stop
 * - Calls /local/v1/voice/transcribe for local Whisper/ONNX STT
 * - Calls /local/v1/voice/clone with tier slot cap badge (1/2/5/unlimited) and explicit raw_audio_deleted=true badge
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VoiceStudioScreen(
    viewModel: TetherPaneViewModel,
    onNavigateBack: () -> Unit,
    onOpenUpgrade: () -> Unit,
    onSendTranscriptToChat: (String) -> Unit,
) {
    val account by viewModel.account.collectAsState()
    val voiceState by viewModel.voiceStudioState.collectAsState()

    var ttsInputText by remember { mutableStateOf("Build finished cleanly with zero errors.") }
    var cloneSlotName by remember { mutableStateOf("My Studio Voice") }

    val voicesForLanguage = remember(voiceState.catalog, voiceState.selectedLang) {
        voiceState.catalog.filter { it.lang == voiceState.selectedLang }
    }
    val slotCapLabel = TierCapabilities.voiceSlotCapLabel(account.tier)
    val canAddSlot = TierCapabilities.canCreateVoiceSlot(account.tier, voiceState.clonedSlots.size)

    LaunchedEffect(Unit) {
        viewModel.refreshVoiceCatalog()
    }

    Scaffold(
        containerColor = TetherPaneColors.Background,
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text("Voice Studio", style = MaterialTheme.typography.titleLarge)
                        Text(
                            text = "Offline STT · 56-Voice TTS · Local Voice Cloning",
                            style = MaterialTheme.typography.labelSmall,
                            color = TetherPaneColors.TextSecondary,
                        )
                    }
                },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.ArrowBack,
                            contentDescription = "Back",
                            tint = TetherPaneColors.TextPrimary,
                        )
                    }
                },
                actions = {
                    IconButton(onClick = { viewModel.refreshVoiceCatalog() }) {
                        Icon(
                            imageVector = Icons.Rounded.Refresh,
                            contentDescription = "Refresh voice catalog",
                            tint = TetherPaneColors.Primary,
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
            voiceState.statusMessage?.let { msg ->
                StatusBadge(label = msg, variant = BadgeVariant.ONLINE_LAN)
            }
            voiceState.errorMessage?.let { err ->
                StatusBadge(label = err, variant = BadgeVariant.ERROR)
            }

            // 1. 7-Language Selector (en, vi, fr, de, ja, ko, zh)
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "Language (${VoiceChatBridgeClient.SUPPORTED_LANGUAGES.size} Languages)",
                        style = MaterialTheme.typography.titleMedium,
                        color = TetherPaneColors.TextPrimary,
                    )
                    StatusBadge(
                        label = "${voiceState.catalog.size} NEURAL VOICES",
                        variant = BadgeVariant.ONLINE_RELAY,
                    )
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .horizontalScroll(rememberScrollState()),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    VoiceChatBridgeClient.SUPPORTED_LANGUAGES.forEach { (code, name) ->
                        FilterChip(
                            selected = voiceState.selectedLang == code,
                            onClick = { viewModel.selectVoiceLanguage(code) },
                            label = { Text("${code.uppercase()} · $name") },
                        )
                    }
                }
            }

            // 2. 56-Voice Neural TTS Catalog (8 voices per language) + Speak / Stop
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
                border = BorderStroke(1.dp, TetherPaneColors.Outline),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = "Neural TTS Voices (${voicesForLanguage.size} in ${voiceState.selectedLang.uppercase()})",
                        style = MaterialTheme.typography.titleMedium,
                        color = TetherPaneColors.TextPrimary,
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .horizontalScroll(rememberScrollState()),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        voicesForLanguage.forEach { voice ->
                            FilterChip(
                                selected = voiceState.selectedVoiceId == voice.voiceId,
                                onClick = { viewModel.selectVoice(voice.voiceId) },
                                label = { Text(voice.displayName) },
                            )
                        }
                    }

                    OutlinedTextField(
                        value = ttsInputText,
                        onValueChange = { ttsInputText = it },
                        label = { Text("Text to speak locally (credentials auto-redacted)") },
                        modifier = Modifier.fillMaxWidth(),
                        minLines = 2,
                    )

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        Button(
                            onClick = { viewModel.speakText(ttsInputText) },
                            enabled = ttsInputText.isNotBlank() && !voiceState.isSpeaking,
                            modifier = Modifier.weight(1f),
                        ) {
                            Icon(Icons.Rounded.PlayArrow, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(modifier = Modifier.width(6.dp))
                            Text(if (voiceState.isSpeaking) "Speaking…" else "Speak")
                        }
                        OutlinedButton(
                            onClick = { viewModel.stopSpeaking() },
                            colors = ButtonDefaults.outlinedButtonColors(contentColor = TetherPaneColors.Error),
                        ) {
                            Icon(Icons.Rounded.Stop, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(modifier = Modifier.width(4.dp))
                            Text("Stop")
                        }
                    }

                    voiceState.lastRedactedPreview?.let { redacted ->
                        Text(
                            text = "Spoken (redacted): $redacted",
                            style = MaterialTheme.typography.labelSmall,
                            color = TetherPaneColors.Secondary,
                        )
                    }
                }
            }

            // 3. Local Speech-to-Text Capture (/local/v1/voice/transcribe)
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
                border = BorderStroke(1.dp, TetherPaneColors.Outline),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Icon(Icons.Rounded.Mic, contentDescription = null, tint = TetherPaneColors.Primary)
                        Text(
                            text = "Local Speech-to-Text (Whisper/ONNX)",
                            style = MaterialTheme.typography.titleMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                    }
                    Text(
                        text = "Audio is transcribed locally on your Windows host over LAN/E2EE—zero third-party cloud uploads.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = TetherPaneColors.TextSecondary,
                    )
                    Button(
                        onClick = { viewModel.triggerLocalTranscribe() },
                        enabled = !voiceState.isTranscribing,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Icon(Icons.Rounded.GraphicEq, contentDescription = null, modifier = Modifier.size(18.dp))
                        Spacer(modifier = Modifier.width(8.dp))
                        Text(
                            if (voiceState.isTranscribing) {
                                "Transcribing (${voiceState.selectedLang.uppercase()})…"
                            } else {
                                "Capture & Transcribe Locally"
                            },
                        )
                    }

                    voiceState.lastTranscript?.let { transcript ->
                        Card(
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(10.dp),
                            colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
                        ) {
                            Column(
                                modifier = Modifier.padding(12.dp),
                                verticalArrangement = Arrangement.spacedBy(8.dp),
                            ) {
                                Text(
                                    text = "Transcript (${voiceState.selectedLang.uppercase()})",
                                    style = MaterialTheme.typography.labelSmall,
                                    color = TetherPaneColors.Primary,
                                )
                                Text(
                                    text = transcript,
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = TetherPaneColors.TextPrimary,
                                )
                                OutlinedButton(onClick = { onSendTranscriptToChat(transcript) }) {
                                    Text("Send to Chat Hub")
                                }
                            }
                        }
                    }
                }
            }

            // 4. Local Personal Voice Cloning (/local/v1/voice/clone) with Slot Caps & raw_audio_deleted=true
            Card(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
                border = BorderStroke(1.dp, TetherPaneColors.Outline),
            ) {
                Column(
                    modifier = Modifier.padding(14.dp),
                    verticalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(
                            text = "Personal Voice Cloning",
                            style = MaterialTheme.typography.titleMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                        StatusBadge(
                            label = "SLOTS ${voiceState.clonedSlots.size} / $slotCapLabel",
                            variant = if (canAddSlot) BadgeVariant.ONLINE_LAN else BadgeVariant.PLAN_LOCKED,
                        )
                    }

                    // Privacy guarantee badge confirming raw reference audio deletion
                    Card(
                        modifier = Modifier.fillMaxWidth(),
                        shape = RoundedCornerShape(10.dp),
                        colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Success.copy(alpha = 0.12f)),
                        border = BorderStroke(1.dp, TetherPaneColors.Success.copy(alpha = 0.45f)),
                    ) {
                        Row(
                            modifier = Modifier.padding(10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Icon(
                                imageVector = Icons.Rounded.Security,
                                contentDescription = "Zero raw audio retention",
                                tint = TetherPaneColors.Success,
                                modifier = Modifier.size(18.dp),
                            )
                            Text(
                                text = "Privacy Lock: raw reference audio is deleted immediately after non-reversible speaker embedding extraction (raw_audio_deleted = true).",
                                style = MaterialTheme.typography.bodyMedium,
                                color = TetherPaneColors.TextPrimary,
                            )
                        }
                    }

                    OutlinedTextField(
                        value = cloneSlotName,
                        onValueChange = { cloneSlotName = it },
                        label = { Text("Voice Slot Label") },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )

                    if (!canAddSlot) {
                        val nextTier = TierCapabilities.nextTierForVoiceSlot(voiceState.clonedSlots.size)
                        TierGateBanner(
                            requiredTier = nextTier,
                            message = "Your ${account.tier.displayName} plan allows $slotCapLabel personal voice slot(s) (1 Free / 2 Pro / 5 Premium / Unlimited Ultra). Upgrade to add more slots.",
                            onUpgradeClick = onOpenUpgrade,
                        )
                    } else {
                        Button(
                            onClick = { viewModel.clonePersonalVoice(cloneSlotName) },
                            enabled = cloneSlotName.isNotBlank() && !voiceState.isCloning,
                            modifier = Modifier.fillMaxWidth(),
                        ) {
                            Text(if (voiceState.isCloning) "Extracting Embedding…" else "Clone Voice Locally (10s sample)")
                        }
                    }

                    if (voiceState.clonedSlots.isNotEmpty()) {
                        Spacer(modifier = Modifier.height(4.dp))
                        voiceState.clonedSlots.forEach { slot ->
                            Card(
                                modifier = Modifier.fillMaxWidth(),
                                shape = RoundedCornerShape(10.dp),
                                colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
                            ) {
                                Row(
                                    modifier = Modifier
                                        .fillMaxWidth()
                                        .padding(12.dp),
                                    verticalAlignment = Alignment.CenterVertically,
                                    horizontalArrangement = Arrangement.SpaceBetween,
                                ) {
                                    Column(modifier = Modifier.weight(1f)) {
                                        Text(
                                            text = "${slot.slotName} (${slot.lang.uppercase()})",
                                            style = MaterialTheme.typography.titleMedium,
                                            color = TetherPaneColors.TextPrimary,
                                        )
                                        Text(
                                            text = "Embedding: ${slot.embeddingSha256.take(16)}…",
                                            style = MaterialTheme.typography.labelSmall,
                                            color = TetherPaneColors.TextSecondary,
                                        )
                                    }
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                                    ) {
                                        Icon(
                                            imageVector = Icons.Rounded.CheckCircle,
                                            contentDescription = "Raw audio deleted",
                                            tint = TetherPaneColors.Success,
                                            modifier = Modifier.size(16.dp),
                                        )
                                        Text(
                                            text = if (slot.rawAudioDeleted) "raw_audio_deleted" else "pending",
                                            style = MaterialTheme.typography.labelSmall,
                                            color = TetherPaneColors.Success,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

            voiceState.tierGatePrompt?.let { reqTier ->
                TierGateBanner(
                    requiredTier = reqTier,
                    message = "Upgrade to ${reqTier.displayName} (${reqTier.monthlyPriceLabel}) to expand Personal Voice Cloning slots.",
                    onUpgradeClick = onOpenUpgrade,
                    onDismiss = { viewModel.dismissVoiceTierGate() },
                )
            }
        }
    }
}
