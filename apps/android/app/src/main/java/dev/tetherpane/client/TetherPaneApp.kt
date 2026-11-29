package dev.tetherpane.client

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.navigation.NavType
import androidx.navigation.compose.NavHost
import androidx.navigation.compose.composable
import androidx.navigation.compose.rememberNavController
import androidx.navigation.navArgument
import dev.tetherpane.client.data.TetherPaneViewModel
import dev.tetherpane.client.ui.ChatMediaHubScreen
import dev.tetherpane.client.ui.HostDiscoveryScreen
import dev.tetherpane.client.ui.LiveStreamScreen
import dev.tetherpane.client.ui.SettingsBillingScreen
import dev.tetherpane.client.ui.VoiceStudioScreen
import dev.tetherpane.client.ui.WelcomePermissionsScreen
import dev.tetherpane.client.ui.theme.TetherPaneTheme

object TetherPaneRoutes {
    const val WELCOME = "welcome"
    const val HOSTS = "hosts"
    const val STREAM = "stream/{hostId}"
    const val SETTINGS = "settings"
    const val VOICE = "voice"
    const val CHAT = "chat"

    fun streamRoute(hostId: String): String = "stream/${java.net.URLEncoder.encode(hostId, "UTF-8")}"
}

@Composable
fun TetherPaneApp(
    viewModel: TetherPaneViewModel = viewModel(),
) {
    TetherPaneTheme {
        val navController = rememberNavController()
        val onboardingDone by viewModel.onboardingCompleted.collectAsState()
        val startDestination = if (onboardingDone) TetherPaneRoutes.HOSTS else TetherPaneRoutes.WELCOME

        NavHost(
            navController = navController,
            startDestination = startDestination,
        ) {
            composable(TetherPaneRoutes.WELCOME) {
                WelcomePermissionsScreen(
                    onContinue = {
                        viewModel.completeOnboarding()
                        navController.navigate(TetherPaneRoutes.HOSTS) {
                            popUpTo(TetherPaneRoutes.WELCOME) { inclusive = true }
                        }
                    },
                )
            }

            composable(TetherPaneRoutes.HOSTS) {
                HostDiscoveryScreen(
                    viewModel = viewModel,
                    onOpenStream = { hostId ->
                        navController.navigate(TetherPaneRoutes.streamRoute(hostId))
                    },
                    onOpenVoiceStudio = {
                        navController.navigate(TetherPaneRoutes.VOICE)
                    },
                    onOpenChatHub = {
                        navController.navigate(TetherPaneRoutes.CHAT)
                    },
                    onOpenSettings = {
                        navController.navigate(TetherPaneRoutes.SETTINGS)
                    },
                )
            }

            composable(
                route = TetherPaneRoutes.STREAM,
                arguments = listOf(navArgument("hostId") { type = NavType.StringType }),
            ) { backStackEntry ->
                val hostId = backStackEntry.arguments?.getString("hostId").orEmpty()
                LiveStreamScreen(
                    hostId = hostId,
                    viewModel = viewModel,
                    onExitStream = { navController.popBackStack() },
                    onOpenUpgrade = { navController.navigate(TetherPaneRoutes.SETTINGS) },
                )
            }

            composable(TetherPaneRoutes.VOICE) {
                VoiceStudioScreen(
                    viewModel = viewModel,
                    onNavigateBack = { navController.popBackStack() },
                    onOpenUpgrade = { navController.navigate(TetherPaneRoutes.SETTINGS) },
                    onSendTranscriptToChat = { transcript ->
                        viewModel.sendChatMessage(transcript)
                        navController.navigate(TetherPaneRoutes.CHAT)
                    },
                )
            }

            composable(TetherPaneRoutes.CHAT) {
                ChatMediaHubScreen(
                    viewModel = viewModel,
                    onNavigateBack = { navController.popBackStack() },
                    onOpenUpgrade = { navController.navigate(TetherPaneRoutes.SETTINGS) },
                )
            }

            composable(TetherPaneRoutes.SETTINGS) {
                SettingsBillingScreen(
                    viewModel = viewModel,
                    onNavigateBack = { navController.popBackStack() },
                )
            }
        }
    }
}
