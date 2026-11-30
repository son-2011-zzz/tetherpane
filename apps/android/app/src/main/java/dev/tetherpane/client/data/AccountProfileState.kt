package dev.tetherpane.client.data

import dev.tetherpane.client.core.SubscriptionTier

data class AccountProfileState(
    val signedIn: Boolean = false,
    val email: String? = null,
    val displayName: String = "Local-Only Mode",
    val cloudApiBaseUrl: String = "https://tetherpane.app",
    val authToken: String? = null,
) {
    val tier: SubscriptionTier = SubscriptionTier.DEFAULT
}
