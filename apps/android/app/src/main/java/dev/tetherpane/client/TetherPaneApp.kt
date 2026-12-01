package dev.tetherpane.client

import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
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
    const val MAIN = "main"

    fun streamRoute(hostId: String): String = "stream/${java.net.URLEncoder.encode(hostId, "UTF-8")}"
}

@Composable
fun TetherPaneApp(
    viewModel: TetherPaneViewModel = viewModel(),
) {
    TetherPaneTheme {
        val navController = rememberNavController()
        val onboardingDone by viewModel.onboardingCompleted.collectAsState()
        val startDestination = if (onboardingDone) TetherPaneRoutes.MAIN else TetherPaneRoutes.WELCOME
        var mainTab by rememberSaveable { mutableStateOf(MainTab.DECK) }
        val openMainTab: (MainTab) -> Unit = { tab ->
            mainTab = tab
            navController.navigate(TetherPaneRoutes.MAIN) {
                popUpTo(TetherPaneRoutes.MAIN) { inclusive = false }
                launchSingleTop = true
            }
        }

        NavHost(
            navController = navController,
            startDestination = startDestination,
        ) {
            composable(TetherPaneRoutes.WELCOME) {
                WelcomePermissionsScreen(
                    onContinue = {
                        viewModel.completeOnboarding()
                        // Shell underneath, pairing on top: back from pairing lands on the Deck HUD.
                        navController.navigate(TetherPaneRoutes.MAIN) {
                            popUpTo(TetherPaneRoutes.WELCOME) { inclusive = true }
                        }
                        navController.navigate(TetherPaneRoutes.HOSTS)
                    },
                )
            }

            composable(TetherPaneRoutes.MAIN) {
                TetherPaneMainShell(
                    viewModel = viewModel,
                    selectedTab = mainTab,
                    onSelectTab = { mainTab = it },
                    onOpenHosts = { navController.navigate(TetherPaneRoutes.HOSTS) { launchSingleTop = true } },
                    onOpenVoice = { navController.navigate(TetherPaneRoutes.VOICE) { launchSingleTop = true } },
                    onOpenSettings = { navController.navigate(TetherPaneRoutes.SETTINGS) { launchSingleTop = true } },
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
                    onOpenChatHub = { openMainTab(MainTab.CHAT) },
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
                )
            }

            composable(TetherPaneRoutes.VOICE) {
                VoiceStudioScreen(
                    viewModel = viewModel,
                    onNavigateBack = { navController.popBackStack() },
                    onSendTranscriptToChat = { transcript ->
                        viewModel.sendChatMessage(transcript)
                        openMainTab(MainTab.CHAT)
                    },
                )
            }

            composable(TetherPaneRoutes.CHAT) {
                ChatMediaHubScreen(
                    viewModel = viewModel,
                    onNavigateBack = { navController.popBackStack() },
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
