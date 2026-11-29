# TetherPane Clean-Room Android Client ProGuard / R8 Rules

# Keep Kotlinx Serialization models
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class dev.tetherpane.client.core.**$$serializer { *; }
-keepclassmembers class dev.tetherpane.client.core.** {
    *** Companion;
}
-keepclasseswithmembers class dev.tetherpane.client.core.** {
    kotlinx.serialization.KSerializer serializer(...);
}

# OkHttp
-dontwarn okhttp3.**
-dontwarn okio.**

# BouncyCastle lightweight crypto APIs
-dontwarn org.bouncycastle.**
-keep class org.bouncycastle.crypto.params.** { *; }
-keep class org.bouncycastle.crypto.signers.** { *; }
-keep class org.bouncycastle.crypto.agreement.** { *; }

# Google Play Billing v7
-keep class com.android.vending.billing.** { *; }
-keep class com.android.billingclient.api.** { *; }
