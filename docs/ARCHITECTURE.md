# Arkitektur och datagränser • 0.3.8

## Körning

Huvudtråden äger fönster, penslar, vy, filter och sorteringsindex. En mätning eller filöppning skapar en arbetstråd. Högst ett svar får plats i Rust-kanalen. En tillfällig timer används medan fönstret väntar. Stängning släpper mottagaren. Ett uteblivet svar eller avbrott ger felstatus. Den föregående mätningen kan vara kvar tills den nya ersätter den. Under uppdatering kan minnesbehovet därför mer än fördubblas.

## Komponenter

* access.rs läser processens nivå och hanterar startläget --win32-only. design.rs ritar navigering och översikt.

* main.rs hanterar fönster, virtuella listor, F5, F6, öppning, sparande och direktanrop från Empty-menyn. theme.rs använder Windows appinställning, med kontrastläge som överordnat.
* data.rs hämtar processer, minnesräknare och resurskartan. Fysiska intervall visas som [Start, End). Processvärden kan ändras mellan anrop.
* native.rs slår upp NtQuerySystemInformation och NtSetSystemInformation i den redan laddade systemmodulen. Systemfrågor begränsas till klass 5 (processlista), 66 (större poolallokeringar), 79 (sidmetadata) och 80 (listor). För klass 79 används förfrågan 17 för intervall, 8 för privata källor och 6 för sidbatcher. Frånvaro av export eller nekad åtkomst behandlas som fel. ABI-förändringar går inte alltid att upptäcka.
* system.rs kontrollerar intervall och sidordning. Varje batch omfattar högst 65 536 sidor. FileInfo ger filnycklar och namn när åtkomst finns. Tvetydiga poolintervall ignoreras. Privilegier återställs via Guard vid normalt återtåg. Återställningsfel avslutar processen med kod 76.
* model.rs summerar användning, status och filnycklar. Endast absoluta sökvägar med exakt lika text slås ihop. Filter bygger index av 32-bitars radnummer vid behov. Standardvyn visar direkt rader i adressordning.
* storage.rs läser RV03 och RV04. RV04 skriver sidnummer, hjälpfält och metadata i little endian, 4 + 4 + 8 byte. En äldre inkluderande slutadress justeras när storleken bekräftar det. GUI använder tillfällig fil och namnbyte. CLI-fångst kräver ny sökväg.
* verify.rs samlar enbart aggregerade mått. Verktyget läser processens CPU-tid, privat allokering, arbetsmängd, GDI- och USER-objekt samt handtag.

## Kompakt representation

Minnesposten består av 64 bitars metadata, 32 bitars hjälpfält och 16 låga bitar av sidnumret. Ett sorterat separat index sparar radstart och de övre 16 bitarna per 256 MiB fysiskt adressblock. Adress = ((övre << 16) | lägre) << 12. Hål mellan sidor bevaras. Förutsättningarna är strikt stigande unika sidnummer och 4 KiB-sidor. Omvänd uppslagning använder två binärsökningar. Sekventiell export går blockvis. Packade fält kopieras som värden. Ta inte en referens till ett potentiellt ojusterat fält.

## Empty

Varje aktiverat menyval skickar ett enda kommando utan dialog. Behörighetskontrollerna finns kvar. Vid framgång visas en kort status och en ny mätning startas. Statusen följer med till dess att mätningen är klar och sparas aldrig i RVY-filen. Vid fel visas status utan omförsök. Arbetsmängder använder klass 80 kommando 2. Systemets arbetsmängd använder SetSystemFileCacheSize med båda gränserna satta till SIZE_T(-1). Modified använder kommando 3, hela Standby 4 och prioritet noll 5. Accepterat anrop behöver inte ge en bestående minskning. Detta är inte ett bevis på likvärdighet med RAMMap.

## Resursgränser och filhantering

* capacity.rs anger gränser i sidantal och byte. När antalet rader överstiger 100 000 000 delas den logiska vyn upp i fönster på 2²⁵ rader. Lokalt radnummer plus startindex ger global rad. Sökning gör motsatt omräkning. Export och totalsummor använder hela följden.
* För ofiltrerade sidor i omvänd adressordning används längden minus ett minus radnumret. Ingen separat lista byggs för den sorteringen. Övriga sorteringar kan använda fyra byte per index. Misslyckad reservation tömmer det ofullständiga indexet och rapporterar fel.
* files.rs centraliserar sökvägskontroll, exklusivt skapande, skrivning, synkronisering och byte av fil vid bekräftad sparning. Direktutmatning via kommandoraden kräver ett nytt filnamn. Filernas sekretess avgörs av den valda mappens faktiska skydd.
* audit.rs räknar om värden för F9. export.rs strömmar CSV radvis. empty.rs kopplar val i Empty-menyn till Windows-kommandon. Dessa moduler samt capacity.rs, storage.rs och model.rs förbjuder unsafe-kod vid kompilering.
