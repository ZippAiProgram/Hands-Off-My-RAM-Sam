# HOMRS (Hands Off My RAM, Sam!)

A fast Windows x64 memory map and process analysis utility written in Rust.  
Inspects live pages, working sets, private commits, standby/modified memory, and page faults across hundreds of processes with fast refresh times.

## Features
- **Processes overview** – View Session, PID, Private, Standby, Modified, Working Set, Private Commit, and Page Faults.
- **Memory cleanup (Empty menu)** – Clear memory lists directly from the app:
  - Empty Working Sets
  - Empty System Working Set
  - Empty Modified Page List
  - Empty Standby List
  - Empty Priority 0 Standby List
- **Fast refresh** – Press `F5` (or click **Refresh**) to update live memory data quickly.
- **Memory & file views** – Explore Overview, Priorities, Page explorer, Address ranges, File usage, and File pages.
- **Filtering** – Quickly filter rows using `Ctrl+F`.

## How to Use
1. Download `HOMRS-0.3.8-Windows-x64-Meny.zip` from this repository.
2. Extract the `.zip` archive to a folder of your choice.
3. Run the executable inside the extracted folder.
4. *(Tip)* Run as **Administrator** if you want full visibility into all system processes, memory pages, and cleanup actions.
