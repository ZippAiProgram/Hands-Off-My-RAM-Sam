# Säker användning

Kör med vanliga rättigheter när det räcker. Öppna endast betrodda RVY-filer. Höj bara behörigheten för en kontrollerad programkopia i en mapp som andra inte kan ändra. Fullständig avläsning beror på Windows-version och behörigheter.

Rapportera problem privat via kanalen där programmet tillhandahölls. Ange programversion, Windows-version, körläge och steg för att återskapa felet. Använd syntetiska data och utelämna processlistor, privata sökvägar och egna mätfiler.

## Empty

Ett val i Empty-menyn startar omedelbart en systemomfattande minnesåtgärd när HOMRS körs med rätt behörighet. Det gäller även i en sparad mätning. Enbart visning av en mätning utlöser ingen tömning. Åtgärden kan tillfälligt öka diskaktiviteten. Programmet gör inga automatiska omförsök.

## Behörigheter

Tryck F8 för att se processens behörigheter. Starta med --win32-only som första argument för att avstå från HOMRS interna minnesanrop, FileInfo och förhöjning. Läget ändrar inte den behörighet som programmet ärvt. Om tillfälligt ändrade privilegier inte kan återställas avslutas programmet med kod 76. Osparade mätningar kan då gå förlorade.

## Lokala filer och systemanrop

Använd en åtkomstskyddad lokal mapp utan länkar till delade platser. Programmet avvisar direkta nätverkssökvägar och identifierade nätverksenheter. Det här är ingen nätverksisolering. Windows-dialoger, omdirigeringar och synktjänster kan ha egen nätverksåtkomst.

Programmet begränsar den fortsatta standardsökningen efter DLL-filer till systemkatalogen. Om Windows nekar inställningen avbryts starten med kod 77. Skyddet omfattar inte bibliotek som redan laddats vid processstart.

Speciellt stora eller felaktiga RVY-filer kan ta mycket tid eller minne. Öppna dem med vanlig behörighet. Åtkomst till hela minneskartan och systemets Empty-kommandon kräver fortfarande högre behörighet. Ingen extern säkerhetscertifiering eller garanti om felfrihet ingår.
