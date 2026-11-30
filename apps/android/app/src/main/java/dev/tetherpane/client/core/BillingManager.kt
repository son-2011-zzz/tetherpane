package dev.tetherpane.client.core

class BillingUiState {
    val activeTier: SubscriptionTier = SubscriptionTier.DEFAULT
    val capabilities: TierSpec = TierCapabilities.specFor()
}
