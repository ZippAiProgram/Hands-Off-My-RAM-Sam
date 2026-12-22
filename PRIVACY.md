# Lokal databehandling

HOMRS visar systemstatistik, processer, namn, PID, sessioner, fysiska och virtuella adresser, filnamn, filoffset och pooltaggar. Avsikten är lokal felsökning av minnesanvändning. Programmet frågar efter metadata. Det har ingen funktion för att spara innehållet på de fysiska sidorna.

En RVY-fil eller exporterad CSV-fil kan innehålla identifierande sökvägar och detaljer om andra användare. Filerna är okrypterade. Spara i en åtkomstskyddad lokal mapp, begränsa åtkomst och radera när syftet är uppfyllt. Skriv inte till delade eller synkroniserade mappar av misstag. Vid avbrott kan temporära filer eller en ofullständig CLI-fil finnas kvar. Dela i första hand DEMO.rvy eller egna syntetiska prov.

Ingen telemetri- eller uppladdningsfunktion har identifierats i programkoden. Windows, filsystemslänkar, molnsynk och andra systemkomponenter kan ha eget nätverksbeteende. Nätverkstrafik har inte verifierats dynamiskt. --check skriver summeringar utan processnamn eller sökvägar. --export-csv sparar detaljer i klartext. --verify skriver sammanräknade värden, --bench kan skriva felmeddelanden och --capture skriver en hel mätning. Rapporter och mätningar saknar automatisk gallring.

Denna produktinformation ersätter inte en organisations bedömning av ansvarig part, rättslig grund, rättigheter, kontaktväg och gallring när den tar emot eller behandlar uppgifter.

HOMRS ber Windows att inte lägga till de valda filerna i listan med senast använda dokument. Det utesluter inte andra lokala spår. Filer för egna mätningar ingår inte i nedladdningspaketet.
