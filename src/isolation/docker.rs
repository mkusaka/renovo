//! Verify included headers on Docker, GitHub and GitLab metadata lists.
//! Only the administrator-approved GET is authorized, even on a 401 or a
//! valid next-page link. Never pass response headers to the planner.
use super::{Denied, RESPONSE_LIMIT};

const HEADER_LIMIT: usize = 64 * 1024;
const BAD: Denied = Denied::InvalidResponse;
const FORBIDDEN: &[&str] = &["content-range", "trailer", "www-authenticate"];

/// Curl decodes the HTTP transfer and appends its three-byte status code.
/// Keep that suffix for the shared metadata status check. Borrow the page
/// from the zeroizing transport buffer without copying any header values.
pub(super) fn single_page(data: &[u8]) -> Result<&[u8], Denied> {
    let (page, link) = framed_page(data)?;
    if link.is_some() {
        return Err(BAD);
    }
    Ok(page)
}

// Only the independently pinned offline reader may consume page links.
pub(super) fn framed_page(data: &[u8]) -> Result<(&[u8], Option<&str>), Denied> {
    inspect(data, |name, _| {
        if name.eq_ignore_ascii_case("x-next-page") {
            Err(BAD)
        } else {
            Ok(())
        }
    })
}

// Only tag-list responses on gitlab.com use this offset pagination contract.
// GitLab may include empty cursor headers and first/last links on one page.
pub(super) fn gitlab_tags<'a>(data: &'a [u8], endpoint: &str) -> Result<(&'a [u8], usize), Denied> {
    let fields = [
        "x-page",
        "x-prev-page",
        "x-next-page",
        "x-total-pages",
        "x-total",
        "x-per-page",
    ];
    let mut values = [None; 6];
    let (body, link) = inspect(data, |name, value| {
        if let Some(i) = fields
            .iter()
            .position(|field| name.eq_ignore_ascii_case(field))
            && values[i].replace(value).is_some()
        {
            return Err(BAD);
        }
        Ok(())
    })?;
    let [page, prev, next, pages, total, size] = values;
    let number = |text: &str| {
        if (text.starts_with('0') && text.len() > 1) || !text.bytes().all(|b| b.is_ascii_digit()) {
            return Err(BAD);
        }
        text.parse::<usize>().ok().filter(|n| *n <= 100).ok_or(BAD)
    };
    let total = number(total.ok_or(BAD)?)?;
    let size = number(size.unwrap_or("20"))?;
    if page.unwrap_or("1") != "1"
        || !prev.unwrap_or_default().is_empty()
        || !next.unwrap_or_default().is_empty()
        || size == 0
        || total > size
        || pages.is_some_and(|n| !(n == "1" || n == "0" && total == 0))
    {
        return Err(BAD);
    }
    if let Some(link) = link {
        let mut seen = 0;
        for item in link.split(',') {
            let (target, rel) = item
                .trim_ascii()
                .strip_prefix('<')
                .and_then(|v| v.split_once(">; rel="))
                .ok_or(BAD)?;
            let flag = match rel {
                "\"first\"" => 1,
                "\"last\"" => 2,
                _ => return Err(BAD),
            };
            let query = target
                .strip_prefix(endpoint)
                .and_then(|s| s.strip_prefix('?'))
                .ok_or(BAD)?;
            if seen & flag != 0
                || !(query == "page=1"
                    || query == format!("page=1&per_page={size}")
                    || query == format!("per_page={size}&page=1"))
            {
                return Err(BAD);
            }
            seen |= flag;
        }
    }
    Ok((body, total))
}

fn inspect<'a>(
    data: &'a [u8],
    mut field: impl FnMut(&str, &'a str) -> Result<(), Denied>,
) -> Result<(&'a [u8], Option<&'a str>), Denied> {
    if data.len() > RESPONSE_LIMIT + 3 {
        return Err(BAD);
    }
    let end = data[..data.len().min(HEADER_LIMIT)]
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or(BAD)?;
    let page = &data[end + 4..];
    let size = page.strip_suffix(b"200").ok_or(BAD)?.len();
    let headers = std::str::from_utf8(&data[..end]).map_err(|_| BAD)?;
    let mut lines = headers.split("\r\n");
    let first = lines.next().ok_or(BAD)?;
    if first.bytes().any(|b| b.is_ascii_control()) {
        return Err(BAD);
    }
    let mut status = first.split_ascii_whitespace();
    let protocol = status.next().ok_or(BAD)?;
    let supported = ["HTTP/1.0", "HTTP/1.1", "HTTP/2", "HTTP/3"];
    if !supported.contains(&protocol) || status.next() != Some("200") {
        return Err(BAD);
    }
    let mut framed = false;
    let mut link = None;
    for line in lines {
        let (name, value) = line.split_once(':').ok_or(BAD)?;
        if name.is_empty()
            || !name.bytes().all(|b| b.is_ascii_graphic())
            || value.bytes().any(|b| b.is_ascii_control() && b != b'\t')
            || FORBIDDEN
                .iter()
                .any(|field| name.eq_ignore_ascii_case(field))
        {
            return Err(BAD);
        }
        let value = value.trim_ascii();
        field(name, value)?;
        if name.eq_ignore_ascii_case("link") {
            if value.is_empty() || link.replace(value).is_some() {
                return Err(BAD);
            }
        } else if name.eq_ignore_ascii_case("content-length") {
            if framed
                || !value.bytes().all(|b| b.is_ascii_digit())
                || value.parse::<usize>().ok() != Some(size)
            {
                return Err(BAD);
            }
            framed = true;
        } else if name.eq_ignore_ascii_case("transfer-encoding") {
            if framed || !value.eq_ignore_ascii_case("chunked") {
                return Err(BAD);
            }
            framed = true;
        }
    }
    Ok((page, link))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn complete_transfers_keep_only_the_body_and_curl_status() {
        for protocol in ["HTTP/1.0", "HTTP/1.1", "HTTP/2", "HTTP/3"] {
            for header in [
                "Content-Length: 2",
                "Transfer-Encoding: chunked",
                "Content-Type: application/json",
            ] {
                let reply = format!("{protocol} 200 OK\r\n{header}\r\n\r\n{{}}200");
                assert_eq!(single_page(reply.as_bytes()).unwrap(), b"{}200");
            }
        }
    }

    #[test]
    fn linked_partial_ambiguous_or_challenged_pages_fail_closed() {
        for header in [
            "Link: </v2/team/base/tags/list?last=x>; rel=next",
            "lInK: <https://other.invalid/tags>",
            "Link : </other>",
            "X-Next-Page: 2",
            "Content-Range: bytes 0-1/20",
            "Trailer: Link",
            "WWW-Authenticate: Bearer",
            "Content-Length: 1",
            "Content-Length: 3",
            "Content-Length: +2",
            "Content-Length: 2\r\ncontent-length: 2",
            "Transfer-Encoding: chunked\r\nContent-Length: 2",
            "Content-Type: text/plain\r\n Link: </other>",
        ] {
            let reply = format!("HTTP/1.1 200 OK\r\n{header}\r\n\r\n{{}}200");
            assert_eq!(single_page(reply.as_bytes()), Err(BAD));
        }
        for reply in [
            "HTTP/2 401\r\nWWW-Authenticate: Bearer realm=\"https://other.invalid\"\r\n\r\n{}401",
            "HTTP/1.1 206 Partial Content\r\n\r\n{}200",
            "HTTP/2 200\r\n\r\n{}206",
            "HTTP/2 200\nLink: </next>\r\n\r\n{}200",
            "HTTP/2 200\r\nLink: </next>\r\n{}200",
            "{}200",
        ] {
            assert_eq!(single_page(reply.as_bytes()), Err(BAD));
        }
        let oversized = format!(
            "HTTP/2 200\r\nX: {}\r\n\r\n{{}}200",
            "x".repeat(HEADER_LIMIT)
        );
        assert_eq!(single_page(oversized.as_bytes()), Err(BAD));
    }
}
