package dev.tetherpane.client.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.automirrored.rounded.Send
import androidx.compose.material.icons.automirrored.rounded.VolumeUp
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Archive
import androidx.compose.material.icons.rounded.AttachFile
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.Mic
import androidx.compose.material.icons.rounded.PushPin
import androidx.compose.material.icons.rounded.Star
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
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
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalClipboardManager
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.unit.dp
import dev.tetherpane.client.R
import dev.tetherpane.client.core.ActionableTranscriptCard
import dev.tetherpane.client.core.ChatMessageDto
import dev.tetherpane.client.core.VoiceChatBridgeClient
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.components.BadgeVariant
import dev.tetherpane.client.ui.components.StatusBadge
import dev.tetherpane.client.ui.theme.TetherPaneColors

/**
 * S18 — Android Chat & Media Hub
 * - Synced multi-conversation list (create, rename, pin, star, archive, delete) via /local/v1/conversations
 * - Push-to-talk + Always-Visible Actionable Text Transcript Card alongside every TTS voice reply (Entrepreneur Fix #4)
 * - Chunked file & video uploads via /local/v1/media/{init,chunk,complete,abort} with SHA-256 checksum
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatMediaHubScreen(
    viewModel: TetherPaneViewModel,
    onNavigateBack: () -> Unit,
) {
    val clipboard = LocalClipboardManager.current
    val chatState by viewModel.chatMediaState.collectAsState()
    val newSessionTitle = stringResource(R.string.chat_new_session)

    var messageDraft by remember { mutableStateOf("") }
    var renameTargetId by remember { mutableStateOf<String?>(null) }
    var renameTitleDraft by remember { mutableStateOf("") }

    val filePickerLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenDocument(),
    ) { uri ->
        if (uri != null) viewModel.uploadMedia(uri)
    }

    LaunchedEffect(Unit) {
        viewModel.refreshConversations()
    }

    val activeConversation = chatState.conversations.firstOrNull { it.id == chatState.activeConversationId }
        ?: chatState.conversations.firstOrNull()
    val visibleMessages = activeConversation?.let { chatState.messagesByConversation[it.id].orEmpty() }.orEmpty()

    Scaffold(
        containerColor = TetherPaneColors.Background,
        topBar = {
            TopAppBar(
                title = {
                    Column {
                        Text(stringResource(R.string.chat_title), style = MaterialTheme.typography.titleLarge)
                        Text(
                            text = stringResource(
                                R.string.chat_upload_summary,
                                activeConversation?.title ?: stringResource(R.string.chat_conversations),
                            ),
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
                    IconButton(onClick = { viewModel.createConversation(newSessionTitle) }) {
                        Icon(Icons.Rounded.Add, contentDescription = stringResource(R.string.chat_new_conversation), tint = TetherPaneColors.Primary)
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
                .padding(horizontal = 14.dp, vertical = 10.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            // 1. Multi-Conversation Synced Bar (select + pin/star/rename/archive/delete)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                chatState.conversations.filterNot { it.archived }.forEach { conv ->
                    val prefix = buildString {
                        if (conv.pinned) append("📌 ")
                        if (conv.starred) append("★ ")
                    }
                    FilterChip(
                        selected = conv.id == activeConversation?.id,
                        onClick = { viewModel.selectConversation(conv.id) },
                        label = { Text("$prefix${conv.title}") },
                    )
                }
            }

            // Active Conversation Quick Actions (Rename / Pin / Star / Archive / Delete)
            if (activeConversation != null) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        FilterChip(
                            selected = chatState.brainSource == "local_agent",
                            onClick = { viewModel.setBrainSource("local_agent") },
                            label = { Text(stringResource(R.string.chat_local_agent)) },
                        )
                        FilterChip(
                            selected = chatState.brainSource == "byok_llm",
                            onClick = { viewModel.setBrainSource("byok_llm") },
                            label = { Text(stringResource(R.string.chat_byok)) },
                        )
                    }
                    Row(horizontalArrangement = Arrangement.spacedBy(2.dp)) {
                        IconButton(
                            onClick = {
                                renameTargetId = activeConversation.id
                                renameTitleDraft = activeConversation.title
                            },
                            modifier = Modifier.size(34.dp),
                        ) {
                            Icon(Icons.Rounded.Edit, contentDescription = stringResource(R.string.action_rename), tint = TetherPaneColors.TextSecondary, modifier = Modifier.size(18.dp))
                        }
                        IconButton(
                            onClick = { viewModel.togglePinConversation(activeConversation.id) },
                            modifier = Modifier.size(34.dp),
                        ) {
                            Icon(
                                Icons.Rounded.PushPin,
                                contentDescription = stringResource(R.string.action_pin),
                                tint = if (activeConversation.pinned) TetherPaneColors.Primary else TetherPaneColors.TextSecondary,
                                modifier = Modifier.size(18.dp),
                            )
                        }
                        IconButton(
                            onClick = { viewModel.toggleStarConversation(activeConversation.id) },
                            modifier = Modifier.size(34.dp),
                        ) {
                            Icon(
                                Icons.Rounded.Star,
                                contentDescription = stringResource(R.string.action_star),
                                tint = if (activeConversation.starred) TetherPaneColors.Warning else TetherPaneColors.TextSecondary,
                                modifier = Modifier.size(18.dp),
                            )
                        }
                        IconButton(
                            onClick = { viewModel.archiveConversation(activeConversation.id) },
                            modifier = Modifier.size(34.dp),
                        ) {
                            Icon(Icons.Rounded.Archive, contentDescription = stringResource(R.string.action_archive), tint = TetherPaneColors.TextSecondary, modifier = Modifier.size(18.dp))
                        }
                        IconButton(
                            onClick = { viewModel.deleteConversation(activeConversation.id) },
                            modifier = Modifier.size(34.dp),
                        ) {
                            Icon(Icons.Rounded.Delete, contentDescription = stringResource(R.string.action_delete), tint = TetherPaneColors.Error, modifier = Modifier.size(18.dp))
                        }
                    }
                }
            }

            // 2. Chunked Media Upload Progress
            if (chatState.uploadInProgress) {
                Card(
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(12.dp),
                    colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
                ) {
                    Column(
                        modifier = Modifier.padding(12.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Row(
                            modifier = Modifier.fillMaxWidth(),
                            horizontalArrangement = Arrangement.SpaceBetween,
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Text(
                                text = stringResource(R.string.chat_uploading, chatState.uploadingFileName ?: stringResource(R.string.chat_file), (chatState.uploadProgress * 100).toInt()),
                                style = MaterialTheme.typography.labelLarge,
                                color = TetherPaneColors.TextPrimary,
                            )
                            TextButton(onClick = { viewModel.cancelActiveUpload() }) {
                                Text(stringResource(R.string.action_abort), color = TetherPaneColors.Error)
                            }
                        }
                        LinearProgressIndicator(
                            progress = { chatState.uploadProgress },
                            modifier = Modifier.fillMaxWidth(),
                        )
                        chatState.lastUploadSha256?.let { sha ->
                            Text(
                                text = stringResource(R.string.chat_sha, sha.take(20)),
                                style = MaterialTheme.typography.labelSmall,
                                color = TetherPaneColors.TextSecondary,
                            )
                        }
                    }
                }
            }

            chatState.uploadStatusMessage?.let { status ->
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    StatusBadge(label = status, variant = BadgeVariant.ONLINE_LAN)
                    IconButton(onClick = { viewModel.clearUploadBanner() }, modifier = Modifier.size(28.dp)) {
                        Icon(Icons.Rounded.Close, contentDescription = stringResource(R.string.action_dismiss), tint = TetherPaneColors.TextSecondary, modifier = Modifier.size(16.dp))
                    }
                }
            }

            // 3. Message Feed with Always-Visible Actionable Text Transcript Cards (Entrepreneur Fix #4)
            LazyColumn(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (visibleMessages.isEmpty()) {
                    item {
                        Card(
                            modifier = Modifier.fillMaxWidth(),
                            shape = RoundedCornerShape(14.dp),
                            colors = CardDefaults.cardColors(containerColor = TetherPaneColors.Surface),
                            border = BorderStroke(1.dp, TetherPaneColors.Outline),
                        ) {
                            Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                Text(stringResource(R.string.chat_synced_workspace), style = MaterialTheme.typography.titleMedium, color = TetherPaneColors.TextPrimary)
                                Text(
                                    text = stringResource(R.string.chat_empty_help),
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = TetherPaneColors.TextSecondary,
                                )
                            }
                        }
                    }
                } else {
                    items(visibleMessages, key = { it.id }) { msg ->
                        ChatMessageRow(
                            message = msg,
                            transcriptCard = if (msg.role == "assistant") {
                                VoiceChatBridgeClient.buildActionableTranscriptCard(msg)
                            } else {
                                null
                            },
                            onCopy = { text -> clipboard.setText(AnnotatedString(text)) },
                            onSendToPc = { text -> viewModel.sendUtf8TextInput(text) },
                            onReplayVoice = { text -> viewModel.speakText(text) },
                        )
                    }
                }
            }

            // 4. Push-to-Talk + Chunked File/Video Upload + Composer Bar
            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = RoundedCornerShape(14.dp),
                color = TetherPaneColors.Surface,
                border = BorderStroke(1.dp, TetherPaneColors.Outline),
            ) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 8.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    IconButton(onClick = { filePickerLauncher.launch(arrayOf("*/*")) }) {
                        Icon(
                            imageVector = Icons.Rounded.AttachFile,
                            contentDescription = stringResource(R.string.chat_upload_file),
                            tint = TetherPaneColors.Primary,
                        )
                    }
                    IconButton(
                        onClick = {
                            viewModel.triggerPushToTalkInChat()
                        },
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.Mic,
                            contentDescription = stringResource(R.string.chat_push_to_talk),
                            tint = TetherPaneColors.Secondary,
                        )
                    }
                    OutlinedTextField(
                        value = messageDraft,
                        onValueChange = { messageDraft = it },
                        placeholder = { Text(stringResource(R.string.chat_message_hint)) },
                        singleLine = true,
                        modifier = Modifier.weight(1f),
                    )
                    Button(
                        onClick = {
                            val trimmed = messageDraft.trim()
                            if (trimmed.isNotEmpty()) {
                                viewModel.sendChatMessage(trimmed)
                                messageDraft = ""
                            }
                        },
                        enabled = messageDraft.isNotBlank(),
                        shape = RoundedCornerShape(10.dp),
                    ) {
                        Icon(Icons.AutoMirrored.Rounded.Send, contentDescription = stringResource(R.string.action_send), modifier = Modifier.size(18.dp))
                    }
                }
            }
        }
    }

    renameTargetId?.let { targetId ->
        AlertDialog(
            onDismissRequest = { renameTargetId = null },
            containerColor = TetherPaneColors.Surface,
            title = { Text(stringResource(R.string.chat_rename_title), color = TetherPaneColors.TextPrimary) },
            text = {
                OutlinedTextField(
                    value = renameTitleDraft,
                    onValueChange = { renameTitleDraft = it },
                    label = { Text(stringResource(R.string.chat_title_field)) },
                    singleLine = true,
                )
            },
            confirmButton = {
                Button(
                    onClick = {
                        viewModel.renameConversation(targetId, renameTitleDraft.trim())
                        renameTargetId = null
                    },
                    enabled = renameTitleDraft.isNotBlank(),
                ) {
                    Text(stringResource(R.string.action_save))
                }
            },
            dismissButton = {
                TextButton(onClick = { renameTargetId = null }) {
                    Text(stringResource(R.string.action_cancel))
                }
            },
        )
    }
}

@Composable
private fun ChatMessageRow(
    message: ChatMessageDto,
    transcriptCard: ActionableTranscriptCard?,
    onCopy: (String) -> Unit,
    onSendToPc: (String) -> Unit,
    onReplayVoice: (String) -> Unit,
) {
    val isUser = message.role == "user"
    val brainSource = when (message.brainSource) {
        "local_agent" -> stringResource(R.string.chat_local_agent)
        "byok_llm" -> stringResource(R.string.chat_byok)
        else -> message.brainSource
    }
    Card(
        modifier = Modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(
            containerColor = if (isUser) TetherPaneColors.Primary.copy(alpha = 0.14f) else TetherPaneColors.Surface,
        ),
        border = BorderStroke(
            width = 1.dp,
            color = if (isUser) TetherPaneColors.Primary.copy(alpha = 0.45f) else TetherPaneColors.Outline,
        ),
    ) {
        Column(
            modifier = Modifier.padding(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = if (isUser) stringResource(R.string.chat_you) else stringResource(R.string.chat_assistant, brainSource),
                    style = MaterialTheme.typography.labelLarge,
                    color = if (isUser) TetherPaneColors.Primary else TetherPaneColors.Secondary,
                )
                if (message.ttsPlayed) {
                    StatusBadge(label = stringResource(R.string.chat_tts_transcript), variant = BadgeVariant.ONLINE_RELAY)
                }
            }
            Text(
                text = message.text,
                style = MaterialTheme.typography.bodyLarge,
                color = TetherPaneColors.TextPrimary,
            )

            // Entrepreneur Fix #4: Always-Visible Actionable Text Transcript Card alongside TTS reply
            if (transcriptCard != null) {
                Card(
                    modifier = Modifier.fillMaxWidth(),
                    shape = RoundedCornerShape(12.dp),
                    colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
                    border = BorderStroke(1.dp, TetherPaneColors.Secondary.copy(alpha = 0.5f)),
                ) {
                    Column(
                        modifier = Modifier.padding(10.dp),
                        verticalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(6.dp),
                        ) {
                            Icon(
                                imageVector = Icons.AutoMirrored.Rounded.VolumeUp,
                                contentDescription = stringResource(R.string.chat_transcript),
                                tint = TetherPaneColors.Secondary,
                                modifier = Modifier.size(16.dp),
                            )
                            Text(
                                text = stringResource(R.string.chat_transcript),
                                style = MaterialTheme.typography.labelSmall,
                                color = TetherPaneColors.Secondary,
                            )
                        }
                        Text(
                            text = transcriptCard.actionSummary,
                            style = MaterialTheme.typography.bodyMedium,
                            color = TetherPaneColors.TextPrimary,
                        )
                        if (transcriptCard.credentialsRedacted) {
                            Text(
                                text = stringResource(R.string.chat_redacted),
                                style = MaterialTheme.typography.labelSmall,
                                color = TetherPaneColors.Warning,
                            )
                        }
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.horizontalScroll(rememberScrollState()),
                        ) {
                            OutlinedButton(
                                onClick = { onCopy(transcriptCard.redactedText) },
                                modifier = Modifier.height(34.dp),
                            ) {
                                Text(stringResource(R.string.action_copy), style = MaterialTheme.typography.labelSmall)
                            }
                            OutlinedButton(
                                onClick = { onSendToPc(transcriptCard.redactedText) },
                                modifier = Modifier.height(34.dp),
                            ) {
                                Text(stringResource(R.string.chat_type_on_pc), style = MaterialTheme.typography.labelSmall)
                            }
                            OutlinedButton(
                                onClick = { onReplayVoice(transcriptCard.redactedText) },
                                modifier = Modifier.height(34.dp),
                            ) {
                                Text(stringResource(R.string.chat_replay), style = MaterialTheme.typography.labelSmall)
                            }
                        }
                    }
                }
            }
        }
    }
}
