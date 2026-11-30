package dev.tetherpane.client.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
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
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import dev.tetherpane.client.R
import dev.tetherpane.client.core.VoiceChatBridgeClient
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.components.BadgeVariant
import dev.tetherpane.client.ui.components.StatusBadge
import dev.tetherpane.client.ui.theme.TetherPaneColors

/**
 * Android Voice Studio with transcription, 56 TTS voices across seven languages, and Personal Voice.
 * - Calls /local/v1/voice/catalog, /local/v1/voice/speak, /local/v1/voice/stop
 * - Requests speech transcription through /local/v1/voice/transcribe
 * - Calls /local/v1/voice/clone with an explicit raw_audio_deleted=true badge
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VoiceStudioScreen(
    viewModel: TetherPaneViewModel,
    onNavigateBack: () -> Unit,
    onSendTranscriptToChat: (String) -> Unit,
) {
    val voiceState by viewModel.voiceStudioState.collectAsState()

    val sampleText = stringResource(R.string.voice_sample_text)
    val defaultVoiceName = stringResource(R.string.voice_default_name)
    var ttsInputText by remember { mutableStateOf(sampleText) }
    var cloneSlotName by remember { mutableStateOf(defaultVoiceName) }
    val referencePicker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocument()) { uri ->
        if (uri != null) viewModel.clonePersonalVoice(cloneSlotName, uri)
    }

    val voicesForLanguage = remember(voiceState.catalog, voiceState.selectedLang) {
        voiceState.catalog.filter { it.lang == voiceState.selectedLang }
    }

    LaunchedEffect(Unit) {
        viewModel.refreshVoiceCatalog()
    }

    Scaffold(
        containerColor = TetherPaneColors.Background,
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(stringResource(R.string.voice_title), style = MaterialTheme.typography.titleLarge)
                        Text(
                            text = stringResource(R.string.voice_subtitle),
                            style = MaterialTheme.typography.labelSmall,
                            color = TetherPaneColors.TextSecondary,
                        )
                    }
                },
                navigationIcon = {
                    IconButton(onClick = onNavigateBack) {
                        Icon(
                            imageVector = Icons.AutoMirrored.Rounded.ArrowBack,
                            contentDescription = stringResource(R.string.action_back),
                            tint = TetherPaneColors.TextPrimary,
                        )
                    }
                },
                actions = {
                    IconButton(onClick = { viewModel.refreshVoiceCatalog() }) {
                        Icon(
                            imageVector = Icons.Rounded.Refresh,
                            contentDescription = stringResource(R.string.voice_refresh),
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
                        text = stringResource(R.string.voice_languages, VoiceChatBridgeClient.SUPPORTED_LANGUAGES.size),
                        style = MaterialTheme.typography.titleMedium,
                        color = TetherPaneColors.TextPrimary,
                    )
                    StatusBadge(
                        label = stringResource(R.string.voice_catalog_count, voiceState.catalog.size),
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
                        text = stringResource(R.string.voice_tts_catalog, voicesForLanguage.size, voiceState.selectedLang.uppercase()),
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
                        label = { Text(stringResource(R.string.voice_speak_input)) },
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
                            Text(if (voiceState.isSpeaking) stringResource(R.string.voice_speaking) else stringResource(R.string.voice_speak))
                        }
                        OutlinedButton(
                            onClick = { viewModel.stopSpeaking() },
                            colors = ButtonDefaults.outlinedButtonColors(contentColor = TetherPaneColors.Error),
                        ) {
                            Icon(Icons.Rounded.Stop, contentDescription = null, modifier = Modifier.size(18.dp))
                            Spacer(modifier = Modifier.width(4.dp))
                            Text(stringResource(R.string.voice_stop))
                        }
                    }

                    voiceState.lastRedactedPreview?.let { redacted ->
                        Text(
                            text = stringResource(R.string.voice_spoken, redacted),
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
                            text = stringResource(R.string.voice_stt_title),
                            style = MaterialTheme.typography.titleMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                    }
                    Text(
                        text = stringResource(R.string.voice_stt_desc),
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
                                stringResource(R.string.voice_transcribing, voiceState.selectedLang.uppercase())
                            } else {
                                stringResource(R.string.voice_transcribe)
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
                                    text = stringResource(R.string.voice_transcript, voiceState.selectedLang.uppercase()),
                                    style = MaterialTheme.typography.labelSmall,
                                    color = TetherPaneColors.Primary,
                                )
                                Text(
                                    text = transcript,
                                    style = MaterialTheme.typography.bodyLarge,
                                    color = TetherPaneColors.TextPrimary,
                                )
                                OutlinedButton(onClick = { onSendTranscriptToChat(transcript) }) {
                                    Text(stringResource(R.string.voice_send_to_chat))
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
                            text = stringResource(R.string.voice_personal_title),
                            style = MaterialTheme.typography.titleMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                        StatusBadge(
                            label = stringResource(R.string.voice_unlimited_slots),
                            variant = BadgeVariant.ONLINE_LAN,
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
                                contentDescription = stringResource(R.string.voice_reference_policy),
                                tint = TetherPaneColors.Success,
                                modifier = Modifier.size(18.dp),
                            )
                            Text(
                                text = stringResource(R.string.voice_reference_desc),
                                style = MaterialTheme.typography.bodyMedium,
                                color = TetherPaneColors.TextPrimary,
                            )
                        }
                    }

                    OutlinedTextField(
                        value = cloneSlotName,
                        onValueChange = { cloneSlotName = it },
                        label = { Text(stringResource(R.string.voice_slot_label)) },
                        singleLine = true,
                        modifier = Modifier.fillMaxWidth(),
                    )

                    Button(
                        onClick = {
                            referencePicker.launch(arrayOf("audio/wav", "audio/x-wav", "audio/vnd.wave"))
                        },
                        enabled = cloneSlotName.isNotBlank() && !voiceState.isCloning,
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        val label = if (voiceState.isCloning) R.string.voice_cloning else R.string.voice_choose_wav
                        Text(stringResource(label))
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
                                            text = stringResource(R.string.voice_embedding, slot.embeddingSha256.take(16)),
                                            style = MaterialTheme.typography.labelSmall,
                                            color = TetherPaneColors.TextSecondary,
                                        )
                                    }
                                    Row(
                                        verticalAlignment = Alignment.CenterVertically,
                                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                                    ) {
                                        if (slot.rawAudioDeleted) {
                                            Icon(
                                                imageVector = Icons.Rounded.CheckCircle,
                                                contentDescription = null,
                                                tint = TetherPaneColors.Success,
                                                modifier = Modifier.size(16.dp),
                                            )
                                        }
                                        Text(
                                            text = if (slot.rawAudioDeleted) stringResource(R.string.voice_reference_deleted) else stringResource(R.string.voice_pending),
                                            style = MaterialTheme.typography.labelSmall,
                                            color = if (slot.rawAudioDeleted) TetherPaneColors.Success else TetherPaneColors.TextSecondary,
                                        )
                                    }
                                }
                            }
                        }
                    }
                }
            }

        }
    }
}
