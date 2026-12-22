use crate::api::{CommentId, IssueDetail};

pub fn conversation_order(detail: &IssueDetail, lead: Option<&CommentId>) -> Vec<usize> {
    let threaded = detail.threaded_comments();
    let mut threads: Vec<Vec<usize>> = Vec::new();

    for (index, entry) in threaded.iter().enumerate() {
        match threads.last_mut() {
            Some(thread) if entry.depth > 0 => thread.push(index),
            _ => threads.push(vec![index]),
        }
    }

    let comments = |thread: &Vec<usize>| {
        thread
            .iter()
            .filter_map(|&index| threaded.get(index))
            .map(|entry| entry.comment)
            .collect::<Vec<_>>()
    };

    threads.sort_by_cached_key(|thread| {
        let comments = comments(thread);
        let leads = lead.is_some_and(|lead| comments.iter().any(|comment| comment.id == *lead));
        let latest = comments.iter().map(|comment| comment.created_at).max();

        (!leads, std::cmp::Reverse(latest))
    });

    threads.into_iter().flatten().collect()
}

pub fn newest_comment(detail: &IssueDetail) -> Option<&CommentId> {
    detail
        .comments
        .iter()
        .max_by_key(|comment| comment.created_at)
        .map(|comment| &comment.id)
}
