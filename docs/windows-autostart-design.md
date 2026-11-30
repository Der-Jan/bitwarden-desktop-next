# Windows 11 Autostart

## Bedienung

Unter **Einstellungen → Allgemein** schaltet **Bitwarden bei der Geräteanmeldung
öffnen** den Autostart für das aktuelle Windows-Benutzerkonto ein oder aus. Die
Option ist standardmäßig aus. Sie ist auch bei gesperrtem Tresor verfügbar.

Nach der Windows-Anmeldung öffnet sich das normale Hauptfenster. Ist das beim
Start ausgewählte Tresorkonto für Windows Hello eingerichtet, erscheint die
übliche PIN- oder Biometrieabfrage. Andernfalls erscheint der Sperrbildschirm.
Ein Start minimiert im Infobereich kann später als separate Einstellung ergänzt
werden. Die erste Version öffnet das Fenster, damit die Anmeldung sichtbar ist.

## Windows-Integration

Den bestehenden Autostart-Dienst um einen Windows-Backend ergänzen. Er ermittelt
den persönlichen Startordner mit `SHGetKnownFolderPath(FOLDERID_Startup)` und
legt dort die Verknüpfung `Bitwarden [Next].lnk` über `IShellLinkW` und
`IPersistFile` an. Die Verknüpfung enthält den absoluten Pfad der laufenden EXE,
das Arbeitsverzeichnis und das eingebettete Programmsymbol. Eine Versionsnummer
im Dateinamen ist für die Registrierung zulässig. Für portable Updates bleibt
die Verknüpfung gültig, wenn die EXE am selben Pfad ersetzt wird. Beim Öffnen der
Einstellungen aus einem anderen Pfad kann die App eine veraltete Verknüpfung
anzeigen und eine Aktualisierung anbieten.

Die Verknüpfung bekommt eine feste app-eigene Kennung in der Beschreibung.
Beim Speichern zuerst eine temporäre Datei im selben Ordner erstellen. Eine
bestehende Datei nur ersetzen oder löschen, wenn sie als app-eigen erkannt
wird. Eine gleichnamige fremde Verknüpfung meldet die App als Konflikt.
Manuell erstellte Verknüpfungen bleiben in der Verantwortung des Benutzers.
Wenn bereits eine solche Verknüpfung auf dieselbe EXE verweist, meldet die App
das und bietet keinen zweiten Start für denselben Pfad an. Beim Lesen von
Verknüpfungen gespeicherte Ziele prüfen, ohne eine Shell-Auflösung auszulösen.

Der Zustand wird beim App-Start und beim Öffnen der Einstellungen aus Windows
gelesen. Die Einstellung zeigt, ob die eigene Verknüpfung vorhanden und ihr
Ziel gültig ist. Windows kann den Start unabhängig davon über die
Autostart-Einstellungen oder eine Richtlinie unterbinden. Ein Hinweis in der
App verweist dafür auf **Windows-Einstellungen → Apps → Autostart**. Die App
ändert keine Windows-Sperren und verwendet keine undokumentierten
Registry-Felder zur Statusermittlung.

Registrierung und Entfernen laufen wie bisher über einen Hintergrund-Task.
Nach einem Fehler bleibt der zuletzt erkannte Zustand sichtbar. Normale und
portable Installationen verwenden denselben Weg. Demo-Profile können sich
nicht registrieren. Der Link enthält keine Konto-ID und keine Anmelde- oder
Tresordaten.

## Gleichzeitige Starts

Windows prüft aktuell den lokalen IPC-Kanal zum bestehenden Hauptprozess. Für
den Fall zweier fast gleichzeitiger Starts braucht Windows zusätzlich eine
Start-Sperre, die vor dem Öffnen des Tresorprofils greift. Sperre und Kanal
sollten pro Windows-Benutzer und Tresorprofil getrennt sein. Der Prozess hält
die Sperre bis zum Ende. Ein regulärer zweiter Start aktiviert die vorhandene
Instanz. Der Autostart-Link kann mit einem eigenen Startargument starten und
bei einer bereits laufenden Instanz ohne Fensteraktivierung enden. Das
Argument ändert weder die Regeln für Windows Hello noch den Sperrzustand.

## Abnahme

- In der Windows-VM ein- und ausschalten, ab- und wieder anmelden und den Start
  über die Anmeldesitzung bestätigen.
- Eine EXE aus einem Pfad mit Leerzeichen und Unicode registrieren und am selben
  Ort ersetzen. Anschließend einen verschobenen Pfad prüfen.
- Eine fremde Verknüpfung, einen manuell gelöschten Link, deaktivierten Windows-
  Autostart und einen gleichzeitigen manuellen Start prüfen.
- Mit eingerichteter Windows-Hello-PIN prüfen, dass der Start die übliche
  Abfrage öffnet und der Tresor nach Abbruch gesperrt bleibt.

Grundlagen
[Windows-Autostart](https://support.microsoft.com/en-us/windows/experience/startup-boot/configure-startup-applications-in-windows)
und [Shell-Verknüpfungen](https://learn.microsoft.com/de-de/windows/win32/shell/links).
