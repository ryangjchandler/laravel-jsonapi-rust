//! `api:export`: write the OpenAPI document to a file.

use laravel::Application;
use laravel::console::Console;
use laravel::container::Inject;

use crate::Api;

/// Write the API's OpenAPI document to a file.
#[derive(clap::Parser)]
#[command(name = "api:export")]
pub struct ExportApi {
    /// The file to write.
    #[arg(long, default_value = "api.json")]
    path: String,
    /// Print the document instead of writing a file.
    #[arg(long)]
    stdout: bool,
}

#[laravel::console::command]
impl ExportApi {
    async fn handle(self, app: &Application, api: Inject<Api>, console: &mut Console) -> laravel::Result<()> {
        let json = api.generate_for(app.routes(), app.config()).to_json();
        if self.stdout {
            console.line(json);
            return Ok(());
        }
        std::fs::write(&self.path, json + "\n")?;
        console.success(format!("The OpenAPI document was written to `{}`.", self.path));
        Ok(())
    }
}
