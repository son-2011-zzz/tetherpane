package dev.tetherpane.client.ui.components

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import dev.tetherpane.client.R
import dev.tetherpane.client.ui.theme.TetherPaneColors

enum class BadgeVariant {
    ONLINE_LAN,
    ONLINE_RELAY,
    OFFLINE,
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
                Text(stringResource(R.string.action_cancel), color = TetherPaneColors.TextPrimary)
            }
        },
    )
}
