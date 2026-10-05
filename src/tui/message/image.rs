#[derive(Debug, Clone)]
pub enum ImageCommand {
    Fetch { url: crate::api::ImageUrl },
    Encode(EncodeImage),
}

#[derive(Debug, Clone, thiserror::Error)]
pub enum ImageFailure {
    #[error(transparent)]
    Fetch(#[from] crate::api::ImageFetchError),
    #[error("the image is not in a supported format")]
    Undecodable,
    #[error("Not connected")]
    Offline,
    #[error("The image worker stopped before loading this image")]
    WorkerStopped,
}

#[derive(Debug, Clone)]
pub struct EncodeImage {
    pub url: crate::api::ImageUrl,
    pub request: crate::tui::render::image::EncodeRequest,
}
