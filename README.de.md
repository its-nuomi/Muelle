<div align="center">

<img width="50%" height="617" alt="Muelle" src="https://github.com/user-attachments/assets/f35f4e8a-b0e3-404a-9f08-52dc8670ccde" />

### Ein schlankes, von macOS inspiriertes Dock für Windows 10 und 11

  Muelle ersetzt die Windows-Taskleiste durch ein anpassbares Dock und eine
  optionale Menüleiste im macOS-Stil.

  [English](README.md) · [Español](README.es.md) · [Français](README.fr.md) · [فارسی](README.fa.md) · **Deutsch**

</div>

<img width="1500" height="436" alt="Dock und Menüleiste" src="https://github.com/user-attachments/assets/3c91b488-214d-453d-a8c2-a9e0dc7f245e" />

<img width="1000" height="259" alt="Vergrößerung der Dock-Symbole" src="https://github.com/user-attachments/assets/e5b2ce63-cec1-4d1d-8ef1-a4fa1c668c40" />

| Clawd-Maskottchen | Genie-Effekt beim Minimieren |
| :---: | :---: |
| ![GIF mit Maskottchen, Dock und Menüleiste](https://github.com/user-attachments/assets/580b235e-6141-493a-a333-8f2b96f3acca) | ![GIF eines Fensters, das mit dem Genie-Effekt ins Dock minimiert wird](https://github.com/user-attachments/assets/878503a8-7286-445d-826b-41c18da013bc) |
| **Vorschau der Bedienung** | **Bedienung im Detail** |
| ![Dock und Menüleiste werden automatisch ausgeblendet und wieder eingeblendet](https://github.com/user-attachments/assets/60a8f7c0-20fc-429b-977f-d5b4b7d97d88) | ![Fenster wird mit dem Genie-Effekt ins Dock minimiert](https://github.com/user-attachments/assets/fbf21cf6-c1c0-4173-9d68-ae883f0d2a45) |

## Funktionen

- Dock in Glasoptik mit fließender Vergrößerung der Symbole beim Darüberfahren
  mit dem Mauszeiger.
- Wähle den Bildschirmrand des Docks unter Einstellungen → Dock →
  *Position auf dem Bildschirm*: links, unten oder rechts. Standard ist unten.
- Unter Einstellungen → Dock → *Angezeigte Apps* kannst du laufende Apps aller
  Bildschirme oder nur die des jeweiligen Bildschirms anzeigen. Angeheftete Apps
  bleiben in jedem Dock verfügbar.
- Apps starten, anheften, neu anordnen und verwalten, einschließlich zuletzt
  verwendeter Apps und geöffneter Fenster.
- Angeheftete Apps zu einem Dock-Symbol gruppieren: Ziehe eine App auf eine
  andere, klicke auf die Gruppe, um ihre Apps aufzufächern, und ziehe eine App
  aus dem Fächer, um sie aus der Gruppe zu entfernen.
- Fahre mit dem Mauszeiger über eine laufende App, um Live-Vorschauen ihrer
  Fenster mit Titel anzuzeigen (unter Einstellungen → Fenster für jede App,
  nur bei mehreren Fenstern oder nie). Fahre über eine Vorschau, um das Fenster
  in voller Größe zu betrachten, ohne es zu aktivieren. Klicke auf eine Vorschau,
  um zu diesem Fenster zu wechseln. Scrolle für weitere Fenster über die
  Vorschauen oder drücke Esc, um sie zu schließen.
- Minimierte Fenster ziehen sich mit dem Genie-Effekt in ihr App-Symbol
  zusammen. Aktiviere Einstellungen → Fenster → *Minimierte Fenster anzeigen*,
  um sie stattdessen als Live-Miniaturansichten rechts im Dock zu behalten.
- Klicke auf die App, die bereits im Vordergrund ist, um sie wie in der
  Windows-Taskleiste zu minimieren.
- Rechtsklick auf eine App öffnet ihre Sprungliste mit Symbolen wie in der
  Windows-Taskleiste: angeheftete und zuletzt verwendete Elemente, eigene
  Kategorien der App und ihre Aufgaben.
- Dateien per Drag-and-drop auf Apps, Downloads oder den Papierkorb ziehen.
- Optionale Uhr am Ende des Docks neben dem Wetter: Uhrzeit und kurzes Datum
  im regionalen Format. Aktiviere sie unter Einstellungen → Dock und ziehe
  sie vor oder hinter die Wetteranzeige.
- Verknüpfungsordner rechts im Dock: Sein Inhalt öffnet sich als Menü mit
  einem Untermenü für jeden enthaltenen Ordner, ähnlich einer Symbolleiste
  in der Windows-10-Taskleiste.
- Sichtbarkeit von Dock und Menüleiste: immer sichtbar, automatisch oder
  intelligent (nur ausgeblendet, wenn das aktive Fenster unter sie reicht).
- Erscheinungsbild: wie Windows, Hell, Dunkel, Milchglas, Klarglas oder
  Liquid Glass; außerdem eine Galerie für Hintergrundbilder mit optionalem
  automatischem Wechsel. Vorschauen sind enthalten; Originale werden einmal
  heruntergeladen und Windows wechselt sie offline.
- Optionaler Systemmonitor in der Menüleiste: CPU, Arbeitsspeicher und
  Netzwerkgeschwindigkeit.
- Suchfenster, das sich über Win+S oder die Suchschaltfläche der Menüleiste
  öffnet. Win+S ersetzt die Windows-Suche in den Stilen Spotlight und Beides;
  der reine Launchpad-Stil lässt die Windows-Suche verfügbar. Die Suche findet
  Apps, Windows-Einstellungen, Dateien nach Name und Inhalt (über den Index
  der Windows-Suche), bietet einen Rechner, Web- und Stichwortsuche sowie
  Offline-Definitionen. Filter oder Strg+1 bis Strg+4 schränken die Ergebnisse
  auf eine Kategorie ein. Die Suche übernimmt Design und Sprache des Docks;
  sie lässt sich unter Einstellungen → Suche konfigurieren oder deaktivieren.
  Definitionen sind nur auf Englisch verfügbar und benötigen das Wörterbuch
  [WordNet 3.1](https://wordnet.princeton.edu/). Führe in einer Kopie dieses
  Repositorys einmal `scripts\Get-Dictionary.ps1` aus.
- Optionale Musikbalken folgen den jüngsten Pegeln des Standard-Audioausgangs;
  keine Audioaufzeichnung und keine Abtastung bei Pause, Ausblendung oder
  Stummschaltung.
- Ein Pixel-Art-Maskottchen für besondere Momente: KI-Kontingente, Akku,
  Netzwerk, Papierkorb und eine tägliche Begrüßung. Der Weihnachtsmann ist
  voreingestellt; Claudes Krabbe, eine Katze, ein Fuchs, ein Capybara, ein Mochi
  und ein Mädchen stehen weiterhin zur Auswahl. Gespeicherte Einstellungen
  bleiben erhalten; eine optionale Pausenerinnerung ist standardmäßig aus.
- Optionale Akkuanzeige für kompatible verbundene Mäuse und Headsets.
  Aktiviere sie unter Einstellungen → Menüleiste → *Akkustand von Zubehör*;
  standardmäßig ist sie deaktiviert.
- Obere Menüleiste mit der App im Vordergrund, Uhr, Netzwerk, Lautstärke,
  Akku, Eingabesprache, gerade verwendetem Mikrofon bzw. Kamera und
  ausgeblendeten Infobereichssymbolen. Außerdem die Schaltflächen Suche und
  Taskansicht, wenn sie in der Windows-Taskleiste aktiviert sind. Die
  Widgets-Schaltfläche ist standardmäßig aus und kann in den Einstellungen
  aktiviert werden. Bei mehreren Bildschirmen zeigt jeder die Leiste an.
  Direkt angezeigte Infobereichssymbole verwenden von Windows zwischengespeicherte
  Bilder und zeigen möglicherweise keine Live-Animationen oder Sprech- bzw.
  Stummschaltzustände; das Menü für ausgeblendete Symbole bleibt nativ.
- Ein Ring vor dem App-Namen öffnet ein Systemmenü ähnlich dem Apple-Menü
  von macOS: Info zu diesem PC, Einstellungen, zuletzt verwendete Apps, sofort
  beenden, Energie sparen, neu starten, herunterfahren, sperren und abmelden.
  Bei Aktionen, durch die Arbeit verloren gehen kann, wird vorher nachgefragt.
  Der Ring füllt sich, wenn das Menü herausspringt. Stattdessen kann das
  Windows-Logo oder ein eigenes Bild verwendet werden: PNG (am besten
  transparent), ICO, JPG oder BMP; quadratisch, 32 bis 1024 Pixel, bis 1 MB.
  Unter Einstellungen → Menüleiste kannst du das Symbol, nur sein Menü oder
  nur seine Animation deaktivieren.
- Ein abgerundetes Island in der Menüleiste für die Nutzungslimits von Claude
  Code, Codex, OpenCode Go, Z.ai GLM Coding Plan, Gemini CLI und Antigravity.
  Z.ai zeigt das 5-Stunden- und das Wochenlimit; für Gemini Pro und Flash
  werden die Kontingente getrennt angezeigt, sofern verfügbar.
  Claude verwendet die Code-Anmeldung; alternativ kann Muelle lokale
  Desktop-Daten nutzen, wenn Konto und Organisation überprüfbar sind und
  das gespeicherte Kontingent höchstens 20 Minuten alt ist. Eine reine
  Web-Anmeldung wird nicht gelesen.
- Separate Einstellungs-App mit sofort wirksamen Änderungen und
  konfigurierbarem Genie-Effekt. Zwölf Sprachen: Englisch, Spanisch,
  Französisch, Deutsch, vereinfachtes Chinesisch, Hindi, Arabisch, Bengalisch,
  Portugiesisch, Russisch, Koreanisch und Persisch. Wähle eine Sprache oder
  übernimm automatisch die Windows-Sprache.

Der Genie-Effekt ist **standardmäßig aktiviert** und lässt sich unter
Einstellungen → Fenster deaktivieren. Solange er aktiviert ist, deaktiviert
Muelle vorübergehend die Windows-Fensterübergänge für überwachte Fenster,
damit die Minimierungsanimation ausgeführt werden kann. Beim Beenden stellt
Muelle die Übergänge wieder her.

## Installation

**[Muelle-Setup.exe herunterladen](https://github.com/crafter-station/Muelle/releases/latest/download/Muelle-Setup.exe)**
(Windows 10 ab Version 1903 oder Windows 11; 64-Bit) oder eine Version aus den
[Releases](https://github.com/crafter-station/Muelle/releases) wählen.

1. Starte `Muelle-Setup.exe`. Die Installation erfolgt nur für dein
   Benutzerkonto: ohne Administratorrechte, ohne Assistenten und in etwa
   zwei Sekunden.
2. Muelle ist neu, deshalb erkennt Windows SmartScreen die Anwendung
   möglicherweise noch nicht und zeigt eine Schutzmeldung an. Wähle **Weitere Informationen →
   Trotzdem ausführen**. Beachte die
   [Richtlinie zur Codesignatur](https://muelle.crafter.run/code-signing-policy).
3. Öffne **Muelle** über das Startmenü und wähle dann **Dock**, um das
   Dock und die obere Menüleiste anzupassen.

## Unter Windows ausprobieren

### Voraussetzungen

- Windows 10 ab Version 1903 oder Windows 11. Unter Windows 10 verwendet
  Muelle die systemeigene Hintergrundunschärfe, wenn die Transparenzeffekte
  von Windows aktiviert sind; andernfalls werden deckende Flächen verwendet.
- Rust mit der MSVC-Toolchain und Visual Studio C++ Build Tools
- Node.js und pnpm

### Dock starten

Im Stammverzeichnis des Repositorys:

```powershell
cargo run -p muelle
```

Das Dock blendet die Taskleiste aus, solange es läuft. Drücke **Strg+C** im
Terminal, um es zu beenden; Muelle sollte die Taskleiste automatisch
wiederherstellen. Falls du die Taskleiste manuell wiederherstellen musst:

```powershell
cargo run -p muelle -- --restore
```

### Einstellungen starten

Lass das Dock laufen, öffne ein zweites Terminal und führe aus:

```powershell
cd apps\settings
pnpm install
pnpm tauri dev
```

Das native Einstellungsfenster öffnet sich. Frontend-Änderungen werden sofort
neu geladen. Starte `tauri dev` nach einer Änderung am Rust-Backend erneut.
Die Einstellungsänderungen werden auf das laufende Dock angewendet.

## Build und Tests

Siehe [CONTRIBUTING.md](CONTRIBUTING.md) für die Anforderungen an Beiträge
und Nachweise für Pull Requests.

Im Stammverzeichnis des Repositorys:

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
```

Um das Einstellungs-Frontend zu erstellen:

```powershell
cd apps\settings
pnpm build
```

## Projektstruktur

| Pfad | Zweck |
|---|---|
| `apps/dock` | Natives Windows-Dock |
| `apps/settings` | Tauri-Einstellungs-App für den Desktop |
| `crates/muelle-core` | Plattformunabhängige Layout- und Animationslogik |
| `crates/muelle-shell` | Windows-Shell-Integration |
| `crates/muelle-config` | Gemeinsame Einstellungen und Speicherung |
| `crates/muelle-search` | Suchfenster, vom Dock als eigener Prozess gestartet |
| `muelle` | Astro-Website |

## Datenschutz

Muelle sammelt keine Daten, verwendet keine Telemetrie und sendet nichts
an das Projekt. Netzwerkfunktionen sind optional:

- **Updates:** Beim Öffnen der Einstellungen fragt Muelle GitHub Releases
  nach einer neueren Version. Einmal täglich, einige Minuten nach dem
  Einschalten deines Computers, prüft Muelle außerdem im Hintergrund auf
  Updates und installiert gefundene Versionen. Deaktiviere die Installation
  unter Einstellungen → System → *Automatisch installieren* oder die
  gesamte Update-Prüfung mit *Automatisch prüfen*.
- **KI-Anbieternutzung:** Solange ein unterstützter Client läuft, liest
  Muelle dessen bestehende lokale Anmeldung und fragt den Anbieter alle
  fünf Minuten bei sichtbarer Anzeige oder beim Klick auf Aktualisieren
  nach verfügbaren Tariflimits. Für Gemini CLI und Antigravity werden
  Gemini-Pro- und Flash-Kontingente getrennt angezeigt, sofern verfügbar.
  Antigravity wird über seinen lokalen Dienst abgefragt. Anmeldedaten bleiben
  im Arbeitsspeicher und werden von Muelle niemals gespeichert.
  Die optionale Ausweichlösung für Claude Desktop liest ausschließlich
  lokale Kontometadaten und gespeicherte Kontingentwerte. Sie entschlüsselt
  keine Desktop-Anmeldedaten und erzeugt keine zusätzlichen HTTP-Anfragen.
  Fehlende, mehrdeutige oder abgelaufene Werte werden nicht angezeigt.
  Für Z.ai Coding Plan liest Muelle den Schlüssel aus der lokalen
  `auth.json` von OpenCode oder aus `ZAI_API_KEY` / `ZHIPU_API_KEY` und
  sendet ihn an den Kontingentdienst von Z.ai. Die Abfragen lassen sich
  unter Einstellungen → Menüleiste → KI-Nutzung deaktivieren.
- **Wetter:** Falls aktiviert, werden ungefähre Windows-Koordinaten für eine
  zwischengespeicherte Vorhersage an Open-Meteo gesendet (bei sichtbarer
  Anzeige alle 30 Minuten, im Energiesparmodus alle 60 Minuten).
  Nach der Windows-Standortfreigabe ermitteln die Einstellungen den
  Ortsnamen des aktuellen Geräts über BigDataCloud und speichern ihn für
  dieselben ungefähren Koordinaten zwischen. Es gibt keine IP-basierte
  Ausweichlösung. BigDataCloud kann anonymisierte Standort-IP-Paare zur
  Verbesserung seiner Geolokalisierungsdaten nutzen. Eine manuelle
  Stadtsuche verwendet Open-Meteo erst beim Absenden der Suchanfrage.
  Wird das Wetter deaktiviert, enden diese Netzwerkabfragen.

Wetterdaten: [Open-Meteo](https://open-meteo.com/) · Ortssuche:
[GeoNames](https://www.geonames.org/) über Open-Meteo ·
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
Temperaturen werden gerundet und Stundenwerte für die Anzeige gruppiert.
Automatische Ortsnamen: [BigDataCloud](https://www.bigdatacloud.com/docs/free-api/free-reverse-geocode-to-city-api).

Die Suche findet auf deinem PC statt: Deine Eingaben werden nirgendwohin
gesendet. Erst wenn du ein Websuchergebnis auswählst, öffnet sich dein Browser.
Was du aus der Suche öffnest, wird in
`%APPDATA%\Muelle\search-history.tsv` gespeichert, um es weiter oben
anzuzeigen. Dies lässt sich unter Einstellungen → Suche deaktivieren oder
löschen.

Details: [muelle.crafter.run/privacy](https://muelle.crafter.run/privacy).
