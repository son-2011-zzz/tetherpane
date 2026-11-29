package dev.stagedesk.client

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import dev.stagedesk.client.data.StageDeskViewModel
import dev.stagedesk.client.ui.ChatMediaHubScreen
import dev.stagedesk.client.ui.HostDiscoveryScreen
import dev.stagedesk.client.ui.LiveStreamScreen
import dev.stagedesk.client.ui.SettingsBillingScreen
import dev.stagedesk.client.ui.VoiceStudioScreen
import dev.stagedesk.client.ui.WelcomePermissionsScreen
import dev.stagedesk.client.ui.theme.StageDeskTheme

object StageDeskRoutes {
    const val WELCOME = "welcome"
    const val HOSTS = "hosts"
    const val STREAM = "stream/{hostId}"
    const val SETTINGS = "settings"
    const val VOICE = "voice"
    const val CHAT = "chat"

    fun streamRoute(hostId: String): String = "stream/${java.net.URLEncoder.encode(hostId, "UTF-8")}"
}

@Composable
fun StageDeskApp(
    viewModel: StageDeskViewModel = viewModel(),
) {
    StageDeskTheme(darkTheme = true) {
        val navController = rememberNavController()
        val onboardingDone by viewModel.onboardingCompleted.collectAsState()
        val startDestination = if (onboardingDone) StageDeskRoutes.HOSTS else StageDeskRoutes.WELCOME

        NavHost(
            navController = navController,
            startDestination = startDestination,
        ) {
            composable(StageDeskRoutes.WELCOME) {
                WelcomePermissionsScreen(
                    onContinue = {
                        viewModel.completeOnboarding()
                        navController.navigate(StageDeskRoutes.HOSTS) {
                            popUpTo(StageDeskRoutes.WELCOME) { inclusive = true }
                        }
                    },
                )
            }

            composable(StageDeskRoutes.HOSTS) {
                HostDiscoveryScreen(
                    viewModel = viewModel,
                    onOpenStream = { hostId ->
                        navController.navigate(StageDeskRoutes.streamRoute(hostId))
                    },
                    onOpenVoiceStudio = {
                        navController.navigate(StageDeskRoutes.VOICE)
                    },
                    onOpenChatHub = {
                        navController.navigate(StageDeskRoutes.CHAT)
                    },
                    onOpenSettings = {
                        navController.navigate(StageDeskRoutes.SETTINGS)
                    },
                )
            }

            composable(
                route = StageDeskRoutes.STREAM,
                arguments = listOf(navArgument("hostId") { type = NavType.StringType }),
            ) { backStackEntry ->
                val hostId = backStackEntry.arguments?.getString("hostId").orEmpty()
                LiveStreamScreen(
                    hostId = hostId,
                    viewModel = viewModel,
                    onExitStream = { navController.popBackStack() },
                    onOpenUpgrade = { navController.navigate(StageDeskRoutes.SETTINGS) },
                )
            }

            composable(StageDeskRoutes.VOICE) {
                VoiceStudioScreen(
                    viewModel = viewModel,
                    onNavigateBack = { navController.popBackStack() },
                    onOpenUpgrade = { navController.navigate(StageDeskRoutes.SETTINGS) },
                    onSendTranscriptToChat = { transcript ->
                        viewModel.sendChatMessage(transcript)
                        navController.navigate(StageDeskRoutes.CHAT)
                    },
                )
            }

            composable(StageDeskRoutes.CHAT) {
                ChatMediaHubScreen(
                    viewModel = viewModel,
                    onNavigateBack = { navController.popBackStack() },
                    onOpenUpgrade = { navController.navigate(StageDeskRoutes.SETTINGS) },
                )
            }

            composable(StageDeskRoutes.SETTINGS) {
                SettingsBillingScreen(
                    viewModel = viewModel,
                    onNavigateBack = { navController.popBackStack() },
                )
            }
        }
    }
}
