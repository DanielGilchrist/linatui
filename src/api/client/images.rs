use super::{Client, IMAGE_BYTE_LIMIT, IMAGE_TIMEOUT};
use crate::api::model::{ImageFetchError, ImageOrigin, ImageUrl, UnsetVariable};
use crate::api::ImagesApi;

#[async_trait::async_trait]
impl ImagesApi for Client {
    async fn image(&self, url: &ImageUrl) -> Result<Vec<u8>, ImageFetchError> {
        let transport = |error: reqwest::Error| ImageFetchError::Transport(error.to_string());
        let request = self
            .http_client
            .get(url.url().clone())
            .timeout(IMAGE_TIMEOUT);
        let request = match url.origin() {
            ImageOrigin::LinearUpload => {
                let authorisation =
                    self.credential
                        .header_value()
                        .map_err(|UnsetVariable(name)| {
                            ImageFetchError::Transport(format!("${name} is not set"))
                        })?;

                request.header("Authorization", authorisation)
            }
            ImageOrigin::External => request,
        };
        let mut response = request.send().await.map_err(transport)?;

        let status = response.status();

        if !status.is_success() {
            return Err(ImageFetchError::Status(status.as_u16()));
        }

        let too_large = ImageFetchError::TooLarge(IMAGE_BYTE_LIMIT);

        if response.content_length().is_some_and(|length| {
            usize::try_from(length).map_or(true, |length| length > IMAGE_BYTE_LIMIT)
        }) {
            return Err(too_large);
        }

        let mut bytes = Vec::new();

        while let Some(chunk) = response.chunk().await.map_err(transport)? {
            if bytes.len().saturating_add(chunk.len()) > IMAGE_BYTE_LIMIT {
                return Err(too_large);
            }

            bytes.extend_from_slice(&chunk);
        }

        Ok(bytes)
    }
}
