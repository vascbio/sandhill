//! Move a published RNA-seq reference between two already attached daemons.

use sandhill_proto::client::{Client, ClientError};
use sandhill_proto::{Call, ReadsReferenceChunk, ReadsReferenceSend, ReadsReferenceSendFile};

#[derive(Debug, thiserror::Error)]
pub enum SendError {
    #[error(transparent)]
    Connection(#[from] ClientError),
    #[error(
        "The reference transfer returned an unexpected offset or file. Check the send review and try again."
    )]
    Progress,
    #[error(
        "The server needs more free space at {0}. Change its reference folder or free some space."
    )]
    Space(String),
    #[error("Sending stopped. You can pick up from the last part the server received.")]
    Stopped,
    #[error("Update Sandhill on the server to send the reference for the full pipeline.")]
    Outdated,
}

/// Send the checked files after the source device has downloaded them. The
/// receiver commits one chunk at a time. After cancellation or disconnection,
/// call this again with the attached clients to resume from the saved offsets.
/// `pipeline` sends the full pipeline's genome and GTF instead of the
/// quick count's files.
pub async fn send_reference(
    local: &Client,
    server: &Client,
    project: &str,
    pipeline: bool,
    mut progress: impl FnMut(&ReadsReferenceSendFile),
) -> Result<ReadsReferenceSend, SendError> {
    let review = server
        .call::<ReadsReferenceSend>(Call::ReadsReferenceSend {
            project: project.into(),
            pipeline,
        })
        .await?;
    if review.pipeline != pipeline {
        return Err(SendError::Outdated);
    }
    send_reviewed_reference(local, server, project, review, |file| {
        progress(file);
        true
    })
    .await
}

/// A false progress reply stops between complete requests, leaving the
/// connection and the receiver's saved offsets available for another try.
/// Each part carries the review's `pipeline`.
pub async fn send_reviewed_reference(
    local: &Client,
    server: &Client,
    project: &str,
    mut review: ReadsReferenceSend,
    mut progress: impl FnMut(&ReadsReferenceSendFile) -> bool,
) -> Result<ReadsReferenceSend, SendError> {
    if !review.space.enough && review.files.iter().any(|f| !f.ready) {
        return Err(SendError::Space(review.space.path));
    }
    for current in &mut review.files {
        if !valid(current) {
            return Err(SendError::Progress);
        }
        if !progress(current) {
            return Err(SendError::Stopped);
        }
        while !current.ready {
            let chunk = local
                .call::<ReadsReferenceChunk>(Call::ReadReadsReferenceChunk {
                    reference: review.reference.clone(),
                    file: current.name.clone(),
                    offset: current.received,
                })
                .await?;
            if chunk.offset != current.received {
                return Err(SendError::Progress);
            }
            let next = server
                .call::<ReadsReferenceSendFile>(Call::ReceiveReadsReferenceChunk {
                    project: project.into(),
                    reference: review.reference.clone(),
                    file: current.name.clone(),
                    chunk,
                    pipeline: review.pipeline,
                })
                .await?;
            if next.name != current.name
                || next.bytes != current.bytes
                || next.received <= current.received
                || !valid(&next)
            {
                return Err(SendError::Progress);
            }
            *current = next;
            if !progress(current) {
                return Err(SendError::Stopped);
            }
        }
    }
    Ok(review)
}

fn valid(file: &ReadsReferenceSendFile) -> bool {
    if file.ready {
        file.received == file.bytes
    } else {
        file.received < file.bytes
    }
}
