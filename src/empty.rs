// SPDX-FileCopyrightText: 2026 Luna Karlsson
// SPDX-License-Identifier: GPL-3.0-only

//! One Empty menu selection dispatches one command, with no automatic retry.
#![forbid(unsafe_code)]
use super::*;

const COMMANDS:[u32;5]=[2,6,3,4,5];
fn value(s:&str)->Option<u64>{s.strip_suffix(" K")?.replace(' ',"").parse().ok()}
fn measure(cmd:u32)->Option<u64>{
    if cmd==2{
        // Same read-only enumeration as the Processes tab.
        let processes=data::processes().ok()?;
        let mut counters=processes.rows.iter().filter_map(|r|value(&r[6])).peekable();
        counters.peek()?;
        return counters.try_fold(0u64,u64::checked_add)
    }
    let (counts,priority,bars)=data::basic().ok()?;
    if cmd!=6 && priority.rows.is_empty(){return None}
    match cmd{
        3=>Some(bars[2]*4),
        4=>Some(bars[1]*4),
        5=>value(&priority.rows[0][1]),
        6=>value(&counts.rows.iter().find(|r|r[0]=="System cache")?[1]),
        _=>None,
    }
}
// No dialog or retry. Sampling is best effort, and never selects a command.
fn run(
    index:usize,
    mut sample:impl FnMut(u32)->Option<u64>,
    execute:impl FnOnce(u32)->Result<(),String>,
)->Result<String,String>{
    let Some(&cmd)=COMMANDS.get(index) else{return Err("Unknown Empty action.".into())};
    let name=EMPTY[index];
    let before=sample(cmd);
    execute(cmd).map_err(|e|format!("{name} | Failed | {}",e.replace(['\r','\n']," ")))?;
    let after=sample(cmd);
    let metric=match cmd{2=>"Working sets",6=>"System cache",_=>"List"};
    let display=|n:Option<u64>|n.map(kb).unwrap_or_else(||"–".into());
    Ok(format!("{name} | Accepted | {metric}  {} → {}",display(before),display(after)))
}

pub fn execute(index:usize)->Result<String,String>{
    run(index,measure,data::empty)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn one_selection_one_command_for_each_of_five_items(){
        for (i,expected) in [2,6,3,4,5].into_iter().enumerate(){
            let mut values=[Some(2048),Some(0)].into_iter();
            let mut calls=vec![];
            let text=run(i,|cmd|{assert_eq!(cmd,expected);values.next().unwrap()},
                |cmd|{calls.push(cmd);Ok(())}).unwrap();
            assert_eq!(calls,[expected]);
            assert!(text.contains("2 048 K → 0 K"));
            assert!(text.starts_with(EMPTY[i]));
            assert!(!text.contains(['?','\r','\n']));
        }
    }
    #[test]fn invalid_selection_cannot_run_or_sample(){
        for index in [5,usize::MAX]{
            assert!(run(index,|_|panic!(),|_|panic!()).is_err());
        }
    }
    #[test]fn failed_command_never_retries_or_reports_success(){
        let mut calls=0;
        let text=run(0,|_|None,|_|{calls+=1;Err("denied\r\nby Windows".into())}).unwrap_err();
        assert_eq!(calls,1);
        assert!(text.contains("denied")&&!text.contains("Accepted")&&!text.contains(['\n','\r']));
    }
    #[test]fn missing_counter_does_not_block_dispatch(){
        let mut calls=vec![];
        let text=run(3,|_|None,|cmd|{calls.push(cmd);Ok(())}).unwrap();
        assert_eq!(calls,[4]);
        assert!(text.contains("Accepted")&&text.contains("– → –"));
    }
    #[test]fn live_read_only_counter(){
        assert!(measure(2).unwrap()>0);
        for cmd in 3..=6{let _=measure(cmd);}
    }
}
