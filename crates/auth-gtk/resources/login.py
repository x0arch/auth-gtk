import sys
import json
import urllib.parse
import gi

gi.require_version('Gtk', '4.0')
gi.require_version('WebKit', '6.0')
from gi.repository import Gtk, WebKit, GLib, Gdk, Gio

url, state = sys.argv[1:3]
result = False
load_error = False
app = Gtk.Application(application_id='io.github.x0arch.AuthGtk.Login', flags=Gio.ApplicationFlags.NON_UNIQUE)

def activate(app):
    window = Gtk.ApplicationWindow(application=app, title='Proton account', default_width=460, default_height=680)
    web = WebKit.WebView(network_session=WebKit.NetworkSession.new_ephemeral())
    settings = web.get_settings()
    settings.set_user_agent('Mozilla/5.0 (X11; Linux x86_64) ProtonAuthenticator/1.1.6 Electron/1.0.0')
    web.set_background_color(Gdk.RGBA(red=0.086, green=0.082, blue=0.078, alpha=1))
    def decide(view, decision, kind):
        global result
        if kind != WebKit.PolicyDecisionType.NAVIGATION_ACTION:
            return False
        target = urllib.parse.urlparse(decision.get_navigation_action().get_request().get_uri())
        params = urllib.parse.parse_qs(target.fragment)
        if 'selector' in params or 'sk' in params:
            decision.ignore()
            if (target.scheme == 'https' and target.hostname in ('authenticator.proton.me', 'account.proton.me')
                    and target.path.rstrip('/').endswith('/login') and params.get('state') == [state]
                    and len(params.get('selector', [''])[0]) > 0 and len(params.get('sk', [''])[0]) > 0):
                print(target.fragment, flush=True)
                result = True
                app.quit()
            return True
        if target.scheme not in ('https', 'about', 'data'):
            decision.ignore()
            return True
        return False
    web.connect('decide-policy', decide)
    def failed(view, event, uri, error):
        global load_error
        # A rejected callback navigation is intentionally cancelled.
        if error.matches(WebKit.NetworkError.quark(), WebKit.NetworkError.CANCELLED):
            return False
        load_error = True
        app.quit()
        return True
    web.connect('load-failed', failed)
    window.set_child(web)
    web.load_uri(url)
    window.present()

app.connect('activate', activate)
app.run([])
sys.exit(0 if result else 3 if load_error else 2)
