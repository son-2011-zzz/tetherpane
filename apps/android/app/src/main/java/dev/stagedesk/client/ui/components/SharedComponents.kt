package dev.stagedesk.client.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import dev.stagedesk.client.core.SubscriptionTier
import dev.stagedesk.client.ui.theme.StageDeskColors

enum class BadgeVariant {
    ONLINE_LAN,
    ONLINE_RELAY,
    OFFLINE,
    PLAN_LOCKED,
    ERROR,
}

@Composable
fun StatusBadge(
    label: String,
    variant: BadgeVariant,
    modifier: Modifier = Modifier,
) {
    val (bgColor, fgColor) = when (variant) {
        BadgeVariant.ONLINE_LAN -> StageDeskColors.Success.copy(alpha = 0.16f) to StageDeskColors.Success
        BadgeVariant.ONLINE_RELAY -> StageDeskColors.Primary.copy(alpha = 0.16f) to StageDeskColors.Primary
        BadgeVariant.OFFLINE -> StageDeskColors.TextSecondary.copy(alpha = 0.16f) to StageDeskColors.TextSecondary
        BadgeVariant.PLAN_LOCKED -> StageDeskColors.Warning.copy(alpha = 0.16f) to StageDeskColors.Warning
        BadgeVariant.ERROR -> StageDeskColors.Error.copy(alpha = 0.18f) to StageDeskColors.Error
    }

    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(999.dp),
        color = bgColor,
        border = BorderStroke(1.dp, fgColor.copy(alpha = 0.35f)),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            Box(
                modifier = Modifier
                    .size(7.dp)
                    .clip(CircleShape)
                    .background(fgColor),
            )
            Text(
                text = label,
                style = MaterialTheme.typography.labelSmall,
                color = fgColor,
            )
        }
    }
}

@Composable
fun TierLockChip(
    requiredTier: SubscriptionTier,
    modifier: Modifier = Modifier,
) {
    val accent = when (requiredTier) {
        SubscriptionTier.PRO -> StageDeskColors.TierPro
        SubscriptionTier.PREMIUM -> StageDeskColors.TierPremium
        SubscriptionTier.ULTRA -> StageDeskColors.TierUltra
        SubscriptionTier.FREE -> StageDeskColors.Secondary
    }
    Surface(
        modifier = modifier,
        shape = RoundedCornerShape(8.dp),
        color = accent.copy(alpha = 0.18f),
        border = BorderStroke(1.dp, accent.copy(alpha = 0.5f)),
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Icon(
                imageVector = Icons.Rounded.Lock,
                contentDescription = "${requiredTier.displayName} required",
                tint = accent,
                modifier = Modifier.size(12.dp),
            )
            Text(
                text = requiredTier.displayName.uppercase(),
                style = MaterialTheme.typography.labelSmall,
                color = accent,
                fontWeight = FontWeight.Bold,
            )
        }
    }
}

@Composable
fun TierGateBanner(
    requiredTier: SubscriptionTier,
    message: String,
    onUpgradeClick: () -> Unit,
    onDismiss: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    val accent = when (requiredTier) {
        SubscriptionTier.PRO -> StageDeskColors.TierPro
        SubscriptionTier.PREMIUM -> StageDeskColors.TierPremium
        SubscriptionTier.ULTRA -> StageDeskColors.TierUltra
        SubscriptionTier.FREE -> StageDeskColors.Primary
    }

    Card(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = StageDeskColors.SurfaceVariant),
        border = BorderStroke(1.dp, accent.copy(alpha = 0.55f)),
    ) {
        Column(modifier = Modifier.padding(14.dp)) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                TierLockChip(requiredTier = requiredTier)
                Text(
                    text = "${requiredTier.displayName} Feature (${requiredTier.monthlyPriceLabel})",
                    style = MaterialTheme.typography.titleMedium,
                    color = StageDeskColors.TextPrimary,
                )
            }
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = message,
                style = MaterialTheme.typography.bodyMedium,
                color = StageDeskColors.TextSecondary,
            )
            Spacer(modifier = Modifier.height(10.dp))
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = onUpgradeClick,
                    colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = Color(0xFF0F172A)),
                ) {
                    Text("Upgrade to ${requiredTier.displayName}")
                }
                if (onDismiss != null) {
                    TextButton(onClick = onDismiss) {
                        Text("Not now", color = StageDeskColors.TextSecondary)
                    }
                }
            }
        }
    }
}

@Composable
fun ConfirmModal(
    title: String,
    body: String,
    confirmLabel: String,
    isDanger: Boolean = false,
    onConfirm: () -> Unit,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = StageDeskColors.Surface,
        title = { Text(title, color = StageDeskColors.TextPrimary) },
        text = { Text(body, color = StageDeskColors.TextSecondary) },
        confirmButton = {
            Button(
                onClick = onConfirm,
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (isDanger) StageDeskColors.Error else StageDeskColors.Primary,
                    contentColor = if (isDanger) Color.White else StageDeskColors.OnPrimary,
                ),
            ) {
                Text(confirmLabel)
            }
        },
        dismissButton = {
            OutlinedButton(onClick = onDismiss) {
                Text("Cancel", color = StageDeskColors.TextPrimary)
            }
        },
    )
}
