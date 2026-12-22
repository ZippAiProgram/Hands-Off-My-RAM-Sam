# Bygg och testa HOMRS

Den här utgåvan bygger på **0.3.8 Empty**. Versionen med öppen källkod använder GNU GPL version 3. Licensinformationen finns i `LICENSE`, `NOTICE.txt`, programmets hjälpmeny och paketets metadata.

## Verktyg

Referensbygget använder Windows x64, Rust och Cargo 1.100.1 för `x86_64-pc-windows-gnu`, MinGW-w64 GCC 16.2.0 UCRT och GNU windres 2.47.20260726. Använd en vanlig användarsession och en lokal projektmapp. Kör kommandona i mappen som innehåller `Cargo.toml`.

Kontrollera att rätt verktyg ligger på sökvägen.

```powershell
rustc -Vv
cargo -V
gcc --version
windres --version
```

Om du har GNU-verktygen installerade via rustup kan du välja rätt Rust-verktygskedja för det aktuella PowerShell-fönstret med `$env:RUSTUP_TOOLCHAIN = 'stable-x86_64-pc-windows-gnu'`. Själva GCC och windres behöver också finnas i PATH.

## Välj paket

| Paket | Var du bygger | Beroenden |
| --- | --- | --- |
| Källkod | I projektmappen | Cargo hämtar windows-sys 0.61.2 och windows-link 0.2.1 vid behov. Versioner och kontrollsummor finns i Cargo.lock. |
| Windows med källkod | I undermappen `source` | `.cargo/config.toml` pekar på `vendor`. När verktygen finns på datorn fungerar bygget utan nätverk. |

### Enbart programmet

```powershell
cargo build --release --locked
.\target\release\HandsOffMyRAM.exe --open DEMO.rvy
```

### Tester och kontroll av programfilen

```powershell
.\Build.ps1
```

Skriptet kör testerna med en testtråd, bygger programmet och startar `Test-Funktion.ps1`. Det kontrollerar bland annat två versioner av RVY-formatet, CSV-exporter, standbyvärden och felaktig indata. Utdata hamnar i en ny mapp med namnet `DemoTest-…`. Testerna simulerar kommandona i Empty-menyn.

För en kontroll från ett rent, uppackat Windows-paket använder du följande i mappen `source`.

```powershell
.\Build.ps1 -Offline -VerifyRelease
```

Jämförelsen använder SHA-256 i `release.sha256`. En annan kompilator, länkare eller byggkonfiguration kan ge en annan kontrollsumma. En matchande kontrollsumma bekräftar att filerna har samma innehåll. Den identifierar inte utgivaren.

Om du bara vill köra Rust-testerna använder du följande.

```powershell
cargo test --release --locked -- --test-threads=1
```

Efter `Build.ps1` kan du köra `.\Test-Windows.ps1 -Rounds 5` för att läsa systemets räknare och kontrollera uppdateringar. Skriptet sparar en rapport i en ny mapp med namnet `Verification-…`. Behåll egna rapporter lokalt.

## Kod och resurser

- [Arkitekturen](ARCHITECTURE.md) beskriver hur vyer och mätningar hänger ihop.
- [Standby](Standby.md) beskriver kontrollerna av prioriteter.
- `build.rs` använder `theme.rc`, `windows.manifest` och `homrs.ico`. Koden som skapar ikonen finns i `qa/icon.rs`.
- Bygg om programmet när du ändrar `NOTICE.txt`. Filen bäddas in i **Help → License / Villkor**.
- `SBOM.cdx.json` listar programmets Cargo-beroenden. [THIRD-PARTY.txt](../THIRD-PARTY.txt) beskriver även verktygskedjans licenser.

## Ändringar i utgåvan med öppen källkod

Den 22 december 2026 fick projektet licensen `GPL-3.0-only`. Byggfiler, licensmeny, filinformation, testskript och dokumentation uppdaterades. Windows-paketet innehåller motsvarande källkod. Den här utgåvan använder samma mätningsfunktioner och filformat som 0.3.8 Empty.
