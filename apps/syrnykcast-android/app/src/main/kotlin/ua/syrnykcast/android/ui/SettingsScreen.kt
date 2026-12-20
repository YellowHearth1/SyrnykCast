package ua.syrnykcast.android.ui

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ListItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.tooling.preview.Preview
import ua.syrnykcast.android.R

/** The app's own settings; for now the one that keeps channels in the app's colours (В-163). */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SettingsScreen(ownLook: Boolean, onOwnLook: (Boolean) -> Unit, onBack: () -> Unit) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(stringResource(R.string.settings_title)) },
                navigationIcon = { BackButton(onBack) },
            )
        },
    ) { padding ->
        Column(Modifier.padding(padding)) {
            // The whole row switches, as Material 3 asks for a list item with a switch.
            ListItem(
                modifier = Modifier.toggleable(value = ownLook, role = Role.Switch, onValueChange = onOwnLook),
                headlineContent = { Text(stringResource(R.string.settings_own_look)) },
                supportingContent = { Text(stringResource(R.string.settings_own_look_hint)) },
                trailingContent = { Switch(checked = ownLook, onCheckedChange = null) },
            )
        }
    }
}

@Preview
@Composable
private fun SettingsScreenPreview() {
    SyrnykTheme(dark = true) { SettingsScreen(ownLook = false, onOwnLook = {}, onBack = {}) }
}
