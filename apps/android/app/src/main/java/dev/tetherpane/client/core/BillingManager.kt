package dev.tetherpane.client.core

import android.app.Activity
import android.content.Context
import com.android.billingclient.api.AcknowledgePurchaseParams
import com.android.billingclient.api.BillingClient
import com.android.billingclient.api.BillingClientStateListener
import com.android.billingclient.api.BillingFlowParams
import com.android.billingclient.api.BillingResult
import com.android.billingclient.api.PendingPurchasesParams
import com.android.billingclient.api.ProductDetails
import com.android.billingclient.api.Purchase
import com.android.billingclient.api.PurchasesUpdatedListener
import com.android.billingclient.api.QueryProductDetailsParams
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.IOException

data class BillingUiState(
    val connected: Boolean = false,
    val loading: Boolean = false,
    val activeTier: SubscriptionTier = SubscriptionTier.FREE,
    val proProductPrice: String = "$4.99/mo",
    val premiumProductPrice: String = "$9.99/mo",
    val statusMessage: String? = null,
    val errorMessage: String? = null,
    val cachedEntitlementTicket: String? = null,
)

/**
 * Google Play Billing Library v7 wrapper supporting Pro & Premium in-app subscriptions
 * plus backend `/api/v1/billing/google-play/verify` receipt verification and entitlement sync.
 */
class BillingManager(
    context: Context,
    private val backendBaseUrl: String = "https://tetherpane.app",
    private val authTokenProvider: () -> String? = { null },
    private val httpClient: OkHttpClient = OkHttpClient(),
) : PurchasesUpdatedListener {

    companion object {
        const val PRODUCT_PRO_MONTHLY = "tetherpane_pro_monthly"
        const val PRODUCT_PREMIUM_MONTHLY = "tetherpane_premium_monthly"
        const val ULTRA_WEB_PORTAL_URL = "https://tetherpane.app/billing?plan=ultra"
    }

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val jsonMediaType = "application/json; charset=utf-8".toMediaType()
    private val productDetailsMap = mutableMapOf<String, ProductDetails>()

    private val _state = MutableStateFlow(BillingUiState())
    val state: StateFlow<BillingUiState> = _state.asStateFlow()

    private val billingClient: BillingClient = BillingClient.newBuilder(context.applicationContext)
        .setListener(this)
        .enablePendingPurchases(
            PendingPurchasesParams.newBuilder()
                .enableOneTimeProducts()
                .enablePrepaidPlans()
                .build(),
        )
        .build()

    fun startConnection() {
        if (billingClient.isReady) {
            querySubscriptionProducts()
            return
        }
        _state.value = _state.value.copy(loading = true, errorMessage = null)
        billingClient.startConnection(
            object : BillingClientStateListener {
                override fun onBillingSetupFinished(result: BillingResult) {
                    if (result.responseCode == BillingClient.BillingResponseCode.OK) {
                        _state.value = _state.value.copy(connected = true, loading = false)
                        querySubscriptionProducts()
                    } else {
                        _state.value = _state.value.copy(
                            connected = false,
                            loading = false,
                            errorMessage = "Play Billing unavailable: ${result.debugMessage}",
                        )
                    }
                }

                override fun onBillingServiceDisconnected() {
                    _state.value = _state.value.copy(connected = false)
                }
            },
        )
    }

    private fun querySubscriptionProducts() {
        val products = listOf(PRODUCT_PRO_MONTHLY, PRODUCT_PREMIUM_MONTHLY).map { id ->
            QueryProductDetailsParams.Product.newBuilder()
                .setProductId(id)
                .setProductType(BillingClient.ProductType.SUBS)
                .build()
        }
        val params = QueryProductDetailsParams.newBuilder()
            .setProductList(products)
            .build()

        billingClient.queryProductDetailsAsync(params) { result, detailsList ->
            if (result.responseCode == BillingClient.BillingResponseCode.OK) {
                var proPrice = _state.value.proProductPrice
                var premiumPrice = _state.value.premiumProductPrice
                for (details in detailsList) {
                    productDetailsMap[details.productId] = details
                    val formatted = details.subscriptionOfferDetails
                        ?.firstOrNull()
                        ?.pricingPhases
                        ?.pricingPhaseList
                        ?.firstOrNull()
                        ?.formattedPrice
                    if (details.productId == PRODUCT_PRO_MONTHLY && formatted != null) {
                        proPrice = "$formatted/mo"
                    } else if (details.productId == PRODUCT_PREMIUM_MONTHLY && formatted != null) {
                        premiumPrice = "$formatted/mo"
                    }
                }
                _state.value = _state.value.copy(
                    proProductPrice = proPrice,
                    premiumProductPrice = premiumPrice,
                )
            }
        }
    }

    fun launchSubscriptionPurchase(activity: Activity, productId: String) {
        val details = productDetailsMap[productId]
        if (!billingClient.isReady || details == null) {
            _state.value = _state.value.copy(
                errorMessage = "Store catalog is loading or unavailable. Try again or upgrade via web portal.",
            )
            return
        }
        val offerToken = details.subscriptionOfferDetails?.firstOrNull()?.offerToken ?: run {
            _state.value = _state.value.copy(errorMessage = "No active subscription offer found.")
            return
        }
        val productParams = BillingFlowParams.ProductDetailsParams.newBuilder()
            .setProductDetails(details)
            .setOfferToken(offerToken)
            .build()
        val flowParams = BillingFlowParams.newBuilder()
            .setProductDetailsParamsList(listOf(productParams))
            .build()

        val result = billingClient.launchBillingFlow(activity, flowParams)
        if (result.responseCode != BillingClient.BillingResponseCode.OK) {
            _state.value = _state.value.copy(
                errorMessage = "Checkout could not launch: ${result.debugMessage}",
            )
        }
    }

    override fun onPurchasesUpdated(result: BillingResult, purchases: MutableList<Purchase>?) {
        when (result.responseCode) {
            BillingClient.BillingResponseCode.OK -> {
                purchases.orEmpty().forEach { purchase ->
                    if (purchase.purchaseState == Purchase.PurchaseState.PURCHASED) {
                        handlePurchasedItem(purchase)
                    }
                }
            }
            BillingClient.BillingResponseCode.USER_CANCELED -> {
                _state.value = _state.value.copy(statusMessage = "Purchase canceled.")
            }
            else -> {
                _state.value = _state.value.copy(
                    errorMessage = "Billing error (${result.responseCode}): ${result.debugMessage}",
                )
            }
        }
    }

    private fun handlePurchasedItem(purchase: Purchase) {
        val productId = purchase.products.firstOrNull() ?: return
        scope.launch {
            _state.value = _state.value.copy(loading = true, errorMessage = null)
            if (!purchase.isAcknowledged) {
                val ackParams = AcknowledgePurchaseParams.newBuilder()
                    .setPurchaseToken(purchase.purchaseToken)
                    .build()
                billingClient.acknowledgePurchase(ackParams) { /* handled server-side as well */ }
            }

            val verifyResult = verifyPurchaseWithBackend(
                purchaseToken = purchase.purchaseToken,
                productId = productId,
            )
            verifyResult.onSuccess { resp ->
                val resolvedTier = SubscriptionTier.fromWireName(resp.subscription.tier)
                _state.value = _state.value.copy(
                    loading = false,
                    activeTier = resolvedTier,
                    cachedEntitlementTicket = resp.entitlementTicket,
                    statusMessage = "Upgraded to ${resolvedTier.displayName}!",
                )
            }.onFailure { err ->
                _state.value = _state.value.copy(
                    loading = false,
                    errorMessage = "Receipt verification pending: ${err.message}",
                )
            }
        }
    }

    suspend fun verifyPurchaseWithBackend(
        purchaseToken: String,
        productId: String,
    ): Result<GooglePlayVerifyResponse> = withContext(Dispatchers.IO) {
        runCatching {
            val payload = GooglePlayVerifyRequest(
                purchaseToken = purchaseToken,
                productId = productId,
            )
            val body = WireProtocol.json.encodeToString(GooglePlayVerifyRequest.serializer(), payload)
                .toRequestBody(jsonMediaType)
            val reqBuilder = Request.Builder()
                .url("${backendBaseUrl.trimEnd('/')}${WireProtocol.PATH_API_BILLING_GOOGLE_PLAY_VERIFY}")
                .post(body)
            authTokenProvider()?.takeIf { it.isNotBlank() }?.let { token ->
                reqBuilder.header("Authorization", "Bearer $token")
            }
            httpClient.newCall(reqBuilder.build()).execute().use { resp ->
                if (!resp.isSuccessful) {
                    throw IOException("Backend verify failed: HTTP ${resp.code}")
                }
                val raw = resp.body?.string() ?: throw IOException("Empty verify response")
                WireProtocol.json.decodeFromString(GooglePlayVerifyResponse.serializer(), raw)
            }
        }
    }

    fun endConnection() {
        runCatching { billingClient.endConnection() }
    }
}
