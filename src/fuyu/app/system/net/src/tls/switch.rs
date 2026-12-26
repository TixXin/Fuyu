use fuyu_system_base::Failure;
use fuyu_system_base::Error;
use fuyu_system_net::tls::{Start, codes};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::reach::Plain;

const LONGEST_LINE: usize = 8 * 1024;
const MOST_LINES: usize = 100;

pub async fn encrypted_next(plain: &mut Plain, start: Start) -> Result<(), Failure> {
    match start {
        Start::AtOnce => Ok(()),
        Start::Imap => imap(plain).await,
        Start::Smtp => smtp(plain).await,
    }
}

async fn imap(plain: &mut Plain) -> Result<(), Failure> {
    let greeting = line(plain).await?;
    if !starts(&greeting, "* OK") {
        return Err(refused(&greeting));
    }
    say(plain, "a STARTTLS\r\n").await?;
    for _ in 0..MOST_LINES {
        let answer = line(plain).await?;
        if starts(&answer, "a OK") {
            return Ok(());
        }
        if !answer.starts_with("* ") {
            return Err(refused(&answer));
        }
    }
    Err(refused("too many lines"))
}

async fn smtp(plain: &mut Plain) -> Result<(), Failure> {
    reply(plain, "220").await?;
    say(plain, "EHLO [127.0.0.1]\r\n").await?;
    reply(plain, "250").await?;
    say(plain, "STARTTLS\r\n").await?;
    reply(plain, "220").await
}

async fn reply(plain: &mut Plain, wanted: &str) -> Result<(), Failure> {
    for _ in 0..MOST_LINES {
        let answer = line(plain).await?;
        if !answer.starts_with(wanted) {
            return Err(refused(&answer));
        }
        if answer.as_bytes().get(3) != Some(&b'-') {
            return Ok(());
        }
    }
    Err(refused("too many lines"))
}

fn starts(line: &str, with: &str) -> bool {
    let word = line.get(..with.len());
    word.is_some_and(|word| word.eq_ignore_ascii_case(with))
        && matches!(line.as_bytes().get(with.len()), None | Some(b' '))
}

fn refused(line: &str) -> Failure {
    let line: String = line.chars().take(200).collect();
    Failure::new(
        codes::NO_ENCRYPTION,
        format!("the server does not switch to encryption: {line}"),
    )
}

async fn say(plain: &mut Plain, text: &str) -> Result<(), Failure> {
    let sent = async {
        plain.write_all(text.as_bytes()).await?;
        plain.flush().await
    };
    sent.await.map_err(hung_up)
}

async fn line(plain: &mut Plain) -> Result<String, Failure> {
    let mut line = Vec::new();
    loop {
        match plain.read_u8().await.map_err(hung_up)? {
            b'\n' => break,
            _ if line.len() == LONGEST_LINE => return Err(refused("a very long line")),
            byte => line.push(byte),
        }
    }
    let line = String::from_utf8_lossy(&line);
    Ok(line.trim_end_matches('\r').to_owned())
}

fn hung_up(error: std::io::Error) -> Failure {
    Error::failed(format!("the server hung up: {error}")).into()
}
