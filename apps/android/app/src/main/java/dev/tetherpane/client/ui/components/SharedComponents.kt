package dev.tetherpane.client.ui.components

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
import dev.tetherpane.client.core.SubscriptionTier
import dev.tetherpane.client.ui.theme.TetherPaneColors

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
        BadgeVariant.ONLINE_LAN -> TetherPaneColors.Success.copy(alpha = 0.16f) to TetherPaneColors.Success
        BadgeVariant.ONLINE_RELAY -> TetherPaneColors.Primary.copy(alpha = 0.16f) to TetherPaneColors.Primary
        BadgeVariant.OFFLINE -> TetherPaneColors.TextSecondary.copy(alpha = 0.16f) to TetherPaneColors.TextSecondary
        BadgeVariant.PLAN_LOCKED -> TetherPaneColors.Warning.copy(alpha = 0.16f) to TetherPaneColors.Warning
        BadgeVariant.ERROR -> TetherPaneColors.Error.copy(alpha = 0.18f) to TetherPaneColors.Error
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
        SubscriptionTier.PRO -> TetherPaneColors.TierPro
        SubscriptionTier.PREMIUM -> TetherPaneColors.TierPremium
        SubscriptionTier.ULTRA -> TetherPaneColors.TierUltra
        SubscriptionTier.FREE -> TetherPaneColors.Secondary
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
        SubscriptionTier.PRO -> TetherPaneColors.TierPro
        SubscriptionTier.PREMIUM -> TetherPaneColors.TierPremium
        SubscriptionTier.ULTRA -> TetherPaneColors.TierUltra
        SubscriptionTier.FREE -> TetherPaneColors.Primary
    }

    Card(
        modifier = modifier.fillMaxWidth(),
        shape = RoundedCornerShape(14.dp),
        colors = CardDefaults.cardColors(containerColor = TetherPaneColors.SurfaceVariant),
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
                    color = TetherPaneColors.TextPrimary,
                )
            }
            Spacer(modifier = Modifier.height(6.dp))
            Text(
                text = message,
                style = MaterialTheme.typography.bodyMedium,
                color = TetherPaneColors.TextSecondary,
            )
            Spacer(modifier = Modifier.height(10.dp))
            Row(
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Button(
                    onClick = onUpgradeClick,
                    colors = ButtonDefaults.buttonColors(containerColor = accent, contentColor = TetherPaneColors.OnPrimary),
                ) {
                    Text("Upgrade to ${requiredTier.displayName}")
                }
                if (onDismiss != null) {
                    TextButton(onClick = onDismiss) {
                        Text("Not now", color = TetherPaneColors.TextSecondary)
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
        containerColor = TetherPaneColors.Surface,
        title = { Text(title, color = TetherPaneColors.TextPrimary) },
        text = { Text(body, color = TetherPaneColors.TextSecondary) },
        confirmButton = {
            Button(
                onClick = onConfirm,
                colors = ButtonDefaults.buttonColors(
                    containerColor = if (isDanger) TetherPaneColors.Error else TetherPaneColors.Primary,
                    contentColor = if (isDanger) Color.White else TetherPaneColors.OnPrimary,
                ),
            ) {
                Text(confirmLabel)
            }
        },
        dismissButton = {
            OutlinedButton(onClick = onDismiss) {
                Text("Cancel", color = TetherPaneColors.TextPrimary)
            }
        },
    )
}
