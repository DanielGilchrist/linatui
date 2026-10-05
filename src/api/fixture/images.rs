use anyhow::Result;

use super::FixtureClient;
use crate::api::model::{ImageFetchError, ImageUrl};
use crate::api::ImagesApi;

#[async_trait::async_trait]
impl ImagesApi for FixtureClient {
    async fn image(&self, _url: &ImageUrl) -> Result<Vec<u8>, ImageFetchError> {
        let mut canvas = image::RgbImage::new(48, 24);

        for (x, y, pixel) in canvas.enumerate_pixels_mut() {
            *pixel = image::Rgb([(x * 5) as u8, (y * 10) as u8, 160]);
        }

        let mut png = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgb8(canvas)
            .write_to(&mut png, image::ImageFormat::Png)
            .map_err(|error| ImageFetchError::Transport(error.to_string()))?;

        Ok(png.into_inner())
    }
}
