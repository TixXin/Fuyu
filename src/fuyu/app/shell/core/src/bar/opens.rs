#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedPage {
    pub id: String,
    pub owner: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpensError {
    NotAPageId,
    BelongsTo(String),
    NoSuchPage,
}

pub fn opens_page<'a>(
    owner: &str,
    opens: Option<&'a str>,
    pages: &[OwnedPage],
) -> Result<Option<&'a str>, OpensError> {
    let Some(opens) = opens else {
        return Ok(None);
    };
    if opens.is_empty() {
        return Err(OpensError::NotAPageId);
    }
    match pages.iter().find(|page| page.id == opens) {
        Some(page) if page.owner == owner => Ok(Some(opens)),
        Some(page) => Err(OpensError::BelongsTo(page.owner.clone())),
        None => Err(OpensError::NoSuchPage),
    }
}
