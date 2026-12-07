//! `api:export`: write the OpenAPI document to a file.

use laravel::Application;
use laravel::console::Console;
use laravel::container::Inject;

use crate::Apis;

/// Write the API's OpenAPI document to a file.
#[derive(clap::Parser)]
#[command(name = "api:export")]
pub struct ExportApi {
    /// The file to write.
    #[arg(long, default_value = "api.json")]
    path: String,
    /// The document to write, by name, when the application has several. Defaults to the first.
    #[arg(long)]
    api: Option<String>,
    /// Print the document instead of writing a file.
    #[arg(long)]
    stdout: bool,
}

#[laravel::console::command]
impl ExportApi {
    async fn handle(self, app: &Application, apis: Inject<Apis>, console: &mut Console) -> laravel::Result<()> {
        let api = match &self.api {
            Some(name) => apis.get(name).ok_or_else(|| {
                let names: Vec<&str> = apis.iter().map(crate::Api::name).collect();
                laravel::Error::msg(format!(
                    "There's no API document named `{name}`. The documents are: {}.",
                    names.join(", ")
                ))
            })?,
            None => apis.iter().next().expect("`Apis` registers at least one document"),
        };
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
