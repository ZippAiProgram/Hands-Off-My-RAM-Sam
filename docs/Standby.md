# Standby • 0.3.8

## Observerat fel

I designutgåvan läste basic() listorna innan fysiska sidor samlades in. Vid en full mätning ersattes översikten av siddata men prioritetstabellen behöll en tidigare avläsning. Regressionstestet standby_refreshes_stale_priority_table visade 6 096 K mot 4 096 K med konstruerade data. Det belägger en intern avvikelse. En specifik extern skillnad mot RAMMap har inte reproducerats.

## Ändring

Snapshot::record räknar endast sidor med listnummer 2 i respektive prioritet 0–7. Data::derive bygger om prioritetsraderna även vid öppning av RVY. Repurposed fortsätter att vara en separat räknare. Ingen extra genomgång av alla sidor och ingen ändring av filformatet behövs. Sidposten är fortfarande 14 byte. Standby visas överst i K utan avrundning i GiB.

## Diagnostik

F9 kontrollerar de åtta prioriteterna mot översiktens total. Fulla mätningar visar också filbackade sidor. Listan över fil-ID:n är en delmängd av minnet. Windows läses vid två skilda tidpunkter i en ny mätning. Ingen avläsning är atomär tillsammans med alla sidbatcher. Sparade mätningar jämförs aldrig mot aktuell Windows-status.

HOMRS-verify.csv innehåller standby_kib, windows_first_kib, windows_last_kib och priority_sum_kib. priority_sum_kib är summan av prioritet 0–7 och lämnas tomt när dessa saknas. I det läget delar visat värde och windows_first_kib samma källa. Likhet mellan dem är ingen oberoende verifiering. Mätningarna innehåller endast aggregat.

## Referenser

- [Sidlistor och prioritetsfält](https://github.com/winsiderss/systeminformer/blob/master/phnt/include/ntmmapi.h)
- [Struktur för Windows minneslistor](https://ntdoc.m417z.com/system_memory_list_information)
- [RAMMap](https://learn.microsoft.com/en-us/sysinternals/downloads/rammap)
