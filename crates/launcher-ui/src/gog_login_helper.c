#include <gtk/gtk.h>
#include <jsc/jsc.h>
#include <webkit/webkit.h>
#include <stdio.h>
#include <string.h>

typedef struct {
    GtkApplication *app;
    const char *start_uri;
    const char *title;
    gboolean done;
    gboolean evaluating;
} LoginCtx;

static void finish_login(LoginCtx *ctx, const gchar *payload) {
    if (ctx->done) {
        return;
    }
    ctx->done = TRUE;
    gchar *line = g_strdup(payload ? payload : "");
    for (char *p = line; *p; p++) {
        if (*p == '\n' || *p == '\r') {
            *p = ' ';
        }
    }
    g_print("%s\n", line);
    fflush(stdout);
    g_free(line);
    g_application_quit(G_APPLICATION(ctx->app));
}

static gboolean is_epic_redirect(const gchar *uri) {
    return g_str_has_prefix(uri, "https://www.epicgames.com/id/api/redirect") ||
           g_str_has_prefix(uri, "https://epicgames.com/id/api/redirect");
}

static void on_js_finished(GObject *object, GAsyncResult *result, gpointer user_data) {
    LoginCtx *ctx = user_data;
    ctx->evaluating = FALSE;
    GError *error = NULL;
    JSCValue *value = webkit_web_view_evaluate_javascript_finish(
        WEBKIT_WEB_VIEW(object), result, &error);
    if (value != NULL) {
        gchar *text = jsc_value_to_string(value);
        if (text != NULL && strstr(text, "authorizationCode") != NULL) {
            finish_login(ctx, text);
        }
        g_free(text);
        g_object_unref(value);
    } else if (error != NULL) {
        g_error_free(error);
    }
}

static void evaluate_page_text(LoginCtx *ctx, WebKitWebView *view) {
    if (ctx->evaluating || ctx->done) {
        return;
    }
    ctx->evaluating = TRUE;
    webkit_web_view_evaluate_javascript(
        view,
        "document.body ? (document.body.innerText || document.body.textContent || '') : ''",
        -1,
        NULL,
        NULL,
        NULL,
        on_js_finished,
        ctx);
}

static void on_uri_changed(GObject *object, GParamSpec *pspec, gpointer user_data) {
    (void)pspec;
    LoginCtx *ctx = user_data;
    const gchar *uri = webkit_web_view_get_uri(WEBKIT_WEB_VIEW(object));
    if (!uri) {
        return;
    }
    if (g_str_has_prefix(uri, "https://embed.gog.com/on_login_success") &&
        strstr(uri, "code=") != NULL) {
        finish_login(ctx, uri);
    } else if (is_epic_redirect(uri)) {
        evaluate_page_text(ctx, WEBKIT_WEB_VIEW(object));
    }
}

static void on_load_changed(WebKitWebView *view, WebKitLoadEvent event, gpointer user_data) {
    if (event != WEBKIT_LOAD_FINISHED) {
        return;
    }
    LoginCtx *ctx = user_data;
    const gchar *uri = webkit_web_view_get_uri(view);
    if (uri != NULL && is_epic_redirect(uri)) {
        evaluate_page_text(ctx, view);
    }
}

static void activate(GtkApplication *app, gpointer user_data) {
    LoginCtx *ctx = user_data;
    GtkWidget *window = gtk_application_window_new(app);
    gtk_window_set_title(GTK_WINDOW(window), ctx->title);
    gtk_window_set_default_size(GTK_WINDOW(window), 960, 720);

    GtkWidget *view = webkit_web_view_new();
    gtk_window_set_child(GTK_WINDOW(window), view);
    g_signal_connect(view, "notify::uri", G_CALLBACK(on_uri_changed), ctx);
    g_signal_connect(view, "load-changed", G_CALLBACK(on_load_changed), ctx);

    gtk_window_present(GTK_WINDOW(window));
    webkit_web_view_load_uri(WEBKIT_WEB_VIEW(view), ctx->start_uri);
}

int main(int argc, char **argv) {
    const char *uri = argc > 1 ? argv[1] : "https://auth.gog.com/";
    const char *title = argc > 2 ? argv[2] : "Sign in";
    LoginCtx ctx = { NULL, uri, title, FALSE, FALSE };
    GtkApplication *app = gtk_application_new(
        "com.decklauncher.goglogin", G_APPLICATION_NON_UNIQUE);
    ctx.app = app;
    g_signal_connect(app, "activate", G_CALLBACK(activate), &ctx);
    int status = g_application_run(G_APPLICATION(app), 1, argv);
    g_object_unref(app);
    return status;
}
