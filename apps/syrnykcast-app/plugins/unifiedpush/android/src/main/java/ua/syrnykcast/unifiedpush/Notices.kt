package ua.syrnykcast.unifiedpush

import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.os.Build
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import org.json.JSONObject
import java.util.Locale

/** Shows a site's notice; a press opens the app. One notice per site replaces the previous one. */
internal object Notices {
    private const val CHANNEL = "streams"
    private const val MAX_TITLE = 80
    private const val MAX_TEXT = 240

    fun show(context: Context, site: String, notice: JSONObject) {
        val manager = NotificationManagerCompat.from(context)
        if (!manager.areNotificationsEnabled()) return
        createChannel(context)
        val open = context.packageManager.getLaunchIntentForPackage(context.packageName)
        val press = open?.let {
            PendingIntent.getActivity(context, site.hashCode(), it, PendingIntent.FLAG_IMMUTABLE)
        }
        val notification = NotificationCompat.Builder(context, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_live)
            .setContentTitle(notice.optString("title").take(MAX_TITLE))
            .setContentText(notice.optString("body").take(MAX_TEXT))
            .setAutoCancel(true)
            .setContentIntent(press)
            .build()
        try {
            manager.notify(site.hashCode(), notification)
        } catch (error: SecurityException) {
            // The person took back the permission to show notifications.
        }
    }

    private fun createChannel(context: Context) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) return
        val ukrainian = Locale.getDefault().language in setOf("uk", "ru", "be")
        val name = if (ukrainian) "Етери" else "Streams"
        val channel = NotificationChannel(CHANNEL, name, NotificationManager.IMPORTANCE_DEFAULT)
        context.getSystemService(NotificationManager::class.java).createNotificationChannel(channel)
    }
}
