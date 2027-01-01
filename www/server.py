#!/usr/bin/env python3
"""
server.py — Serveur de développement local pour liturgical-calendar-wasm.

Réécriture SPA : toute requête vers un chemin non-fichier est servie par
index.html. Permet le routage par chemin (/2026/12/25) sans configuration
supplémentaire.

Les artefacts .kald et .lits sont servis depuis ../artifacts/, sans duplication
dans le répertoire www/.

Usage :
    python3 server.py              # port 8080 par défaut
    python3 server.py 9000         # port personnalisé
"""

import os
import stat
import sys
from http.server import HTTPServer, SimpleHTTPRequestHandler
from urllib.parse import unquote


WWW_DIR = os.path.dirname(os.path.abspath(__file__))
ARTIFACTS_DIR = os.path.normpath(
    os.path.join(WWW_DIR, os.pardir, "artifacts")
)

# Extensions d'assets techniques : si un fichier portant l'une de ces extensions
# est manquant, on renvoie une 404 — JAMAIS un fallback vers index.html (sinon
# le navigateur recevrait du HTML là où il attend du JS/CSS/WASM/fonte/etc.).
ASSET_EXTENSIONS = (
    ".wasm",
    ".kald",
    ".lits",
    ".js",
    ".css",
    ".png",
    ".jpg",
    ".jpeg",
    ".gif",
    ".svg",
    ".ico",
    ".webmanifest",
    ".json",
    ".html",
    ".woff",
    ".woff2",
    ".ttf",
    ".otf",
    ".map",
)


class SpaHandler(SimpleHTTPRequestHandler):
    # Invariant réseau : forcer les types MIME requis pour le pipeline WASM / DOD.
    extensions_map = SimpleHTTPRequestHandler.extensions_map.copy()
    extensions_map.update({
        ".wasm": "application/wasm",
        ".kald": "application/octet-stream",
        ".lits": "application/octet-stream",
    })

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=WWW_DIR, **kwargs)

    @staticmethod
    def _decoded_url_path(path):
        # send_head() reçoit self.path avant le décodage effectué normalement
        # dans SimpleHTTPRequestHandler.translate_path().
        # On décode explicitement pour détecter les routes et traversées encodées.
        raw_path = path.split("?", 1)[0].split("#", 1)[0]
        return unquote(raw_path, errors="surrogatepass")

    @staticmethod
    def _is_artifacts_path(decoded):
        # Correspond à /artifacts et à ses descendants, mais pas à
        # /artifacts-other ou /artifacts_something.
        return decoded == "/artifacts" or decoded.startswith("/artifacts/")

    def _artifact_target(self, decoded):
        if not self._is_artifacts_path(decoded):
            return None

        if decoded.startswith("/artifacts/"):
            rel = decoded[len("/artifacts/"):]
        else:
            rel = ""

        # Un NUL dans un chemin n'est jamais un nom de fichier valide.
        if "\x00" in rel:
            return None

        try:
            root = os.path.realpath(ARTIFACTS_DIR)
            target = os.path.realpath(os.path.join(root, rel))

            # Vérification du confinement physique, y compris après résolution
            # des liens symboliques. commonpath évite les faux positifs liés
            # à une simple comparaison de préfixes.
            common = os.path.commonpath((root, target))
            if os.path.normcase(common) != os.path.normcase(root):
                return None

        except (OSError, ValueError):
            return None

        return target

    def send_head(self):
        # Ce traitement couvre GET et HEAD : les deux méthodes héritées
        # utilisent send_head() pour obtenir le flux à servir.
        decoded = self._decoded_url_path(self.path)

        if not self._is_artifacts_path(decoded):
            return super().send_head()

        target = self._artifact_target(decoded)
        if target is None:
            self.send_error(404, "File not found")
            return None

        try:
            # Ouvrir le chemin résolu, puis vérifier le fichier effectivement
            # ouvert plutôt que de se fier uniquement à un test préalable.
            file = open(target, "rb")
            file_stat = os.fstat(file.fileno())

            if not stat.S_ISREG(file_stat.st_mode):
                file.close()
                self.send_error(404, "File not found")
                return None

        except (OSError, ValueError):
            self.send_error(404, "File not found")
            return None

        content_type = self.guess_type(target) or "application/octet-stream"

        self.send_response(200)
        self.send_header("Content-type", content_type)
        self.send_header("Content-Length", str(file_stat.st_size))
        self.send_header(
            "Last-Modified",
            self.date_time_string(file_stat.st_mtime),
        )
        self.end_headers()

        return file

    def do_GET(self):
        # Isolation du chemin sans query string.
        path_clean = self.path.split("?", 1)[0]

        # Les artefacts sont des ressources statiques :
        # aucune requête de cet espace ne doit passer par le fallback SPA.
        if self._is_artifacts_path(self._decoded_url_path(self.path)):
            super().do_GET()
            return

        # Résolution du chemin physique pour le routage SPA.
        candidate = os.path.join(WWW_DIR, path_clean.lstrip("/"))

        # Routage SPA : si la ressource n'existe pas ou est un dossier
        # (cas de `/` → WWW_DIR lui-même, et `/2019` → n'existe pas),
        # on sert index.html ; app.js lira window.location.pathname pour router.
        if not os.path.exists(candidate) or os.path.isdir(candidate):
            ext = os.path.splitext(path_clean)[1].lower()
            if ext not in ASSET_EXTENSIONS:
                self.path = "/index.html"

        super().do_GET()

    def log_message(self, fmt, *args):
        # Silence les logs de ressources statiques (.wasm, .kald, .lits, .js).
        if any(
            self.path.endswith(ext)
            for ext in (".wasm", ".kald", ".lits", ".js", ".css")
        ):
            return

        super().log_message(fmt, *args)


if __name__ == "__main__":
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 8080
    server = HTTPServer(("0.0.0.0", port), SpaHandler)

    print(f"http://0.0.0.0:{port}/")
    print("Exemples :")
    print(f"  http://0.0.0.0:{port}/             → date du jour")
    print(f"  http://0.0.0.0:{port}/2026/12/25   → chemin (réécriture SPA active)")
    print(f"  http://0.0.0.0:{port}/2026         → année en cours")

    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nArrêt.")
    finally:
        server.server_close()
