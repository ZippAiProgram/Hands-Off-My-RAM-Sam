Hands Off My RAM, Sam! 0.3.8 • Windows 11 x64
Öppen källkod under GNU GPL version 3 (GPL-3.0-only).

EMPTY • ÖPPEN KÄLLKOD • 22 DECEMBER 2026

STORA LISTOR
Över 100 000 000 rader visar HOMRS högst 33 554 432 rader åt gången.
Ctrl+Page Down går framåt och Ctrl+Page Up bakåt. Statusfältet visar
var i listan du är. Skriv en hexadress i Page explorer och tryck Enter
för att hoppa till rätt del. Summeringarna omfattar hela mätningen.
CSV innehåller alla filtrerade rader även om de ligger i olika delar.
Stora exporter och sorteringar kan ta tid och tillfälligt låsa fönstret.

LOKALA FILER
Välj en privat, lokal mapp. Direkta nätverkssökvägar, nätverksenheter,
enhetsnamn och alternativa dataströmmar godtas inte. Undvik länkar
och molnsynk för känsliga mätningar. Filer lagras i klartext.
Använd .txt för --check, .csv för --export-csv och .rvy för --capture.
Vid för lite minne kan du få begränsad mätning eller felstatus.

KOM IGÅNG
Packa upp hela ZIP-filen och dubbelklicka på HandsOffMyRAM.exe.
Prova File > Open > DEMO.rvy innan du gör en egen mätning.
Ingen installation krävs. EXE-filen saknar digital signatur.
Hämta programmet från en betrodd källa och kontrollera dess SHA-256.
Om Windows visar en varning, kontrollera ursprunget innan du fortsätter.

I Help > License / Villkor visas en sammanfattning. Hela licensen
finns i LICENSE. Du får ändra och dela programmet enligt GNU GPLv3.
I Windows-paketet finns källkoden och bygganvisningar i mappen source.
I källkodspaketet bygger du först programmet enligt README.md.
Se THIRD-PARTY.txt och licenses för de medföljande komponenterna.

VIKTIGT
Alla fem Empty-val körs direkt när du väljer dem. De påverkar hela
systemet även när DEMO.rvy eller en annan sparad mätning är öppen.
Skydda egna RVY-filer eftersom de kan innehålla
personliga sökvägar. Se PRIVACY.md och SECURITY.md.

WINDOWS OCH BEHÖRIGHETER • F8
Starta som vanligt. Öppna Help > Windows access eller tryck F8 för att
se behörighetsnivå och läge. File > Run as administrator startar en
separat kopia via Windows när du själv väljer det. Ett nej respekteras.
F6 och systemets Empty-kommandon kräver en bekräftat förhöjd process.

För ett läge utan programmets interna NT-frågor om minnet, starta från
PowerShell i den uppackade mappen med följande kommando.

.\HandsOffMyRAM.exe --win32-only

Ange --win32-only först. Läget har vanliga minnesräknare och processer.
Du kan öppna sparade mätningar. Nya mätningar saknar Standby, Priorities,
fysiska sidor, adressintervall och filvyer. Empty och administratörsstart
är avstängda. Windows kontrastläge stöds, annars används ljust tema.
Läget är ingen sandlåda. Starta från en vanlig, icke förhöjd terminal.
Det påverkar inte Windows egna eller körbibliotekens interna anrop.

KONTROLL OCH EXPORT
F9 kontrollerar summor och visar hur många värden som saknas. Läs
unavailable som otillgängligt, mismatch som avvikelse och different
som skillnad mellan adressintervall och sidlista. F9 jämför internt.
Ctrl+E exporterar den aktuella vyn som kommaseparerad UTF-8 med rubriker.
I File pages följer synliga grupper och öppna detaljrader med. Summera
inte båda radtyperna tillsammans. De avser samma minne. Tänk på att
CSV kan innehålla privata uppgifter. Stora exporter kan ta tid och
låsa fönstret under skrivningen. För stora datamängder finns även
följande kommandon i en separat terminal.

.\HandsOffMyRAM.exe --open DEMO.rvy
.\HandsOffMyRAM.exe --check DEMO.rvy kontroll.txt
.\HandsOffMyRAM.exe --export-csv DEMO.rvy 7 filsidor.csv

Välj 1–7 i samma ordning som i vänstermenyn. Vid export via kommandorad
innehåller vy 7 en rad per filbunden sida med sökvägen på varje rad.
Filer som redan finns skrivs inte över av kommandona. Felkod 1 betyder
läsfel, 2 fel argument, 5 skrivfel, 6 avvikelse och 7 saknade siddata
vid kontroll. Använd RVY för att öppna mätningen igen. Vid CSV-import i
kalkylblad, läs kolumner som text för att behålla exakta adresser och
namn. Formelliknande text kan ha fått en inledande apostrof.

STANDBY
Jämför Overview och Priorities i samma mätning. F9 kontrollerar
summorna. F5 hämtar nya värden.
I Overview visas Standby i K (1 024 byte). Kontrollera raden Total.
För fulla mätningar används samma insamlade sidor i båda vyerna.
I begränsat läge används Windows summerade prioritetsräknare.
I rapporten från --verify anger windows_first_kib och windows_last_kib
Windows värden vid mätningens början och slut.
De är separata avläsningar och utgör inga minimi- eller maximivärden.
För sparade mätningar används bara uppgifterna i filen.
Vid jämförelse med RAMMap, använd Use Counts > Total > Standby.
Värden för en process eller fil omfattar enbart en del av minnet.
Minnet kan ändras även mellan tätt efterföljande uppdateringar.

GRÄNSSNITT
Välj vy i vänstermenyn med Ctrl+1 till Ctrl+7. Ctrl+Tab växlar framåt
och Ctrl+Skift+Tab bakåt. Refresh eller F5 hämtar nya mätvärden.
Översikten grupperar Modified och Modified No Write i All modified.
Free + zeroed summerar två sidlistor. Tabellen visar exakta K-värden.
Den vågräta färglisten visar sidlistorna, den lodräta visar minnestyper.
I kontrastläge används text och systemfärger.

ANVÄNDNING
1. Ctrl+F fokuserar sökfältet. Välj All columns för att söka i hela raden.
2. För att begära full mätning i normalläget, välj File > Run as administrator och godkänn
   Windows-dialogen om du vill köra med utökad behörighet. Då öppnas ett
   nytt fönster. Använd enbart en betrodd kopia från en egen mapp.
3. Prova annars File > Open > DEMO.rvy. Detta är syntetiska data för alla
   sju vyerna med två testfiler. F5 återgår till en ny, verklig mätning.
   Begränsat läge ger Windows-räknare i stället för en full sidmatris.
   Page explorer, File usage och File pages kräver siddata.

Så fungerar vyerna
• Overview visar typer lodrätt och sidlistor vågrätt. Settings > Colors
  ändrar färgerna i den aktuella sessionen. Enheterna K är 1 024 byte.
• Processes visar privat arbetsminne, PID, session och övriga räknare.
  Standby och Modified visas när sidornas processnycklar matchar PID.
  Streck betyder att värdet saknas. Processer kan avslutas under avläsning.
• Priorities visar prioritet 0–7 och återanvända sidor.
• Page explorer har en rad per fysisk 4 KiB-sida. Ctrl+F fokuserar filtret.
  Välj kolumn, t.ex. List och skriv Standby. Ange exakta adresser med 0x.
  Image visas för filbundna sidor. Offset visas i byte med 512 byte per enhet i offsetfältet.
• Address ranges visar fysiska intervall från Windows resurskarta.
  End minus Start ger storleken i byte.
• File usage summerar residenta filbundna sidor per identifierad sökväg.
  Namn kan vara NT-sökvägar eller saknas.
  Dubbelklicka för att gå till motsvarande rad i File pages.
• File pages öppnar en fil i taget med plustecknet eller dubbelklick.
  Path och Size sorterar huvudrader. Övriga kolumner sorterar sidor
  inom filen. Filtret kan söka i sidornas egna kolumner. Clear tar bort filter.

File > Save (Ctrl+S) sparar hela mätningen i eget .rvy-format.
File > Open (Ctrl+O) läser .rvy från denna version. RAMMaps .rmp stöds inte.
Filerna innehåller metadata som sökvägar, PID och virtuella adresser. Inga minnesinnehåll sparas.
Öppna bara betrodda filer. Full avläsning använder Windows interna gränssnitt
Superfetch och FileInfo som kan ändras eller nekas även för administratörer.
Den nya kodgränsen är 4 TiB för 4 KiB-sidor. Gränsen har provats med
syntetiska poster i omgångar. Full avläsning på en dator med så mycket
RAM återstår. För 64 GiB tar sidlistan cirka 224 MiB plus adressindex.
För 1 TiB tar den 3,5 GiB och för 4 TiB 14 GiB. Sortering efter andra
kolumner än adress och filtrering kan kräva ytterligare arbetsminne.
Vid uppdatering kan två mätningar finnas i minnet samtidigt.

Empty-menyn arbetar alltid mot den verkliga datorn även vid öppnad mätning.
Ingen bekräftelse eller resultatruta visas. Statusfältet visar svaret.
Vid ett accepterat kommando läser HOMRS in en ny mätning. Om Windows
nekar åtgärden står felet i statusfältet och den aktuella vyn är kvar.
Före- och eftervärden är ögonblicksbilder. Ett streck betyder att
räknaren saknas. För Working Sets summeras läsbara processer. Delade
sidor kan räknas flera gånger. För System Working Set visas System cache,
där Standby också ingår.
Ett accepterat anrop garanterar ingen bestående minskning. Tömning av arbetsminne eller cache kan
orsaka diskaktivitet och tillfälligt sämre prestanda. Empty System Working
Set använder Windows SetSystemFileCacheSize med båda gränserna satta till
SIZE_T(-1). Ingen automatisk tömning. Förväntad effekt på olika versioner
av Windows har inte kunnat bekräftas här.

KONTROLLER
--smoke startar en dold fönsterkontroll av de sju vyerna.
--verify 5 kör fem uppdateringar och skapar HOMRS-verify.csv.
--bench skapar HandsOffMyRAM-benchmark.txt i arbetsmappen.
--self-trim påverkar programmets egen arbetsmängd och skapar
HandsOffMyRAM-self-test.txt. Använd en skrivbar mapp för rapporter.
Befintliga rapporter skrivs inte över. Byt mapp för nästa körning.
