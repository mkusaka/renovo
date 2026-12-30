//! Offline name and metadata-based grouping. Source URLs come from the caller.
use serde_json::{Value, json};

fn monorepo(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "angularmaterial" => &["/^@angular/material/", "/^@angular/cdk/"],
        "apache-camel" => &["/^org.apache.camel:/"],
        "apache-poi" => &["/^org.apache.poi:/"],
        "aws-java-sdk" => &["/^com.amazonaws:aws-java-sdk-/"],
        "aws-java-sdk-v2" => &["/^software.amazon.awssdk:/"],
        "axis2" => &["/^org.apache.axis2:/"],
        "babel6" => &["/^babel6$/"],
        "clarity" => &["/^@cds//", "/^@clr//"],
        "embroider" => &["/^@embroider//"],
        "forge" => &["/^@forge//"],
        "fullcalendar" => &["/^@fullcalendar//"],
        "oracle-database" => &[
            "/^com.oracle.database.jdbc:/",
            "/^com.oracle.database.nls:/",
        ],
        "oxlint" => &["oxlint", "@oxlint/plugins", "eslint-plugin-oxlint"],
        "prometheus-simpleclient" => &["/^io.prometheus:simpleclient/"],
        "russh" => &["/^russh$/", "/^russh-keys$/"],
        "solid" => &[
            "@solid-design-system/tokens",
            "@solid-design-system/styles",
            "@solid-design-system/components",
        ],
        "spfx" => &["/^@microsoft/sp-/", "/^@microsoft/eslint-.+-spfx$/"],
        "spock" => &[r"/^org\.spockframework:spock-/"],
        "syncfusion-dotnet" => &[r"/^Syncfusion\./"],
        "testing-library" => &["/^@testing-library//"],
        "wordpress" => &["/^@wordpress/"],
        _ => return None,
    })
}

fn source_selector(id: &str) -> Option<&'static [&'static str]> {
    Some(match id {
        "angular" => &["https://github.com/angular/angular"],
        "angular-cli" => &["https://github.com/angular/angular-cli"],
        "angular-eslint" => &["https://github.com/angular-eslint/angular-eslint"],
        "arrow-rs" => &["https://github.com/apache/arrow-rs"],
        "astro" => &["https://github.com/withastro/astro"],
        "aws-cdk" => &["https://github.com/aws/aws-cdk"],
        "aws-sdk-go" => &["https://github.com/aws/aws-sdk-go"],
        "aws-sdk-go-v2" => &["https://github.com/aws/aws-sdk-go-v2"],
        "aws-sdk-js-v3" => &["https://github.com/aws/aws-sdk-js-v3"],
        "aws-sdk-rust" => &[
            "https://github.com/smithy-lang/smithy-rs",
            "https://github.com/awslabs/smithy-rs",
            "https://github.com/awslabs/aws-sdk-rust",
        ],
        "axum" => &["https://github.com/tokio-rs/axum"],
        "babel" => &["https://github.com/babel/babel"],
        "eslint" => &["https://github.com/eslint/eslint"],
        "gatsby" => &["https://github.com/gatsbyjs/gatsby"],
        "hapijs" => &["https://github.com/hapijs/**"],
        "jest" => &[
            "https://github.com/facebook/jest",
            "https://github.com/jestjs/jest",
        ],
        "lodash" => &["https://github.com/lodash/**"],
        "nextjs" => &[
            "https://github.com/zeit/next.js",
            "https://github.com/vercel/next.js",
        ],
        "ngrx" => &["https://github.com/ngrx/**"],
        "nuxtjs" => &[
            "https://github.com/nuxt/nuxt.js",
            "https://github.com/nuxt/nuxt",
        ],
        "nx" => &["https://github.com/nrwl/nx**"],
        "octokit" => &["https://github.com/octokit/**"],
        "opentelemetry-rust" => &["https://github.com/open-telemetry/opentelemetry-rust"],
        "opentelemetry-rust-contrib" => {
            &["https://github.com/open-telemetry/opentelemetry-rust-contrib"]
        }
        "php-enqueue" => &["https://github.com/php-enqueue/**"],
        "playwright" => &["https://github.com/microsoft/playwright"],
        "prisma" => &[
            "https://github.com/prisma/orm",
            "https://github.com/prisma/prisma",
            "https://github.com/prisma/prisma-cli",
        ],
        "react" => &[
            "https://github.com/facebook/react",
            "https://github.com/react/react",
        ],
        "react-router" => &[
            "https://github.com/ReactTraining/react-router",
            "https://github.com/remix-run/react-router",
        ],
        "rust-analyzer" => &["https://github.com/rust-lang/rust-analyzer"],
        "rust-futures" => &["https://github.com/rust-lang/futures-rs"],
        "rust-wasm-bindgen" => &["https://github.com/wasm-bindgen/wasm-bindgen"],
        "semantic-release" => &["https://github.com/semantic-release/**"],
        "sentry-rust" => &["https://github.com/getsentry/sentry-rust"],
        "serde" => &["https://github.com/serde-rs/serde"],
        "storybook" => &["https://github.com/storybookjs/storybook"],
        "swc" => &["https://github.com/swc-project/**"],
        "tailwindcss" => &["https://github.com/tailwindlabs/tailwindcss"],
        "tanstack-form" => &["https://github.com/TanStack/form"],
        "tanstack-query" => &["https://github.com/TanStack/query"],
        "tanstack-router" => &["https://github.com/TanStack/router"],
        "tanstack-table" => &["https://github.com/TanStack/table"],
        "tanstack-virtual" => &["https://github.com/TanStack/virtual"],
        "tokio-prost" => &["https://github.com/tokio-rs/prost"],
        "tokio-tracing" => &["https://github.com/tokio-rs/tracing"],
        "turbo" => &[
            "https://github.com/vercel/turbo",
            "https://github.com/vercel/turborepo",
        ],
        "twig" => &["https://github.com/twigphp/**"],
        "typescript-eslint" => &["https://github.com/typescript-eslint/typescript-eslint"],
        "vite-plus" => &["https://github.com/voidzero-dev/vite-plus"],
        "vitest" => &["https://github.com/vitest-dev/vitest"],
        "vue" => &[
            "https://github.com/vuejs/vue",
            "https://github.com/vuejs/core",
        ],
        "vue-cli" => &["https://github.com/vuejs/vue-cli"],
        "vue-language-tools" => &["https://github.com/vuejs/language-tools"],
        "vueuse" => &["https://github.com/vueuse/vueuse"],
        _ => return None,
    })
}

fn package_selector(id: &str) -> Option<Value> {
    Some(match id {
        "apollographql" => json!({"matchSourceUrls":["https://github.com/apollographql/**"]}),
        "gatsby" => json!({"extends":["monorepo:gatsby"]}),
        "vitePlus" => json!({"extends":["monorepo:vite-plus","monorepo:vitest"]}),
        "jsUnitTest" => json!({"matchPackageNames":[
            "@types/chai","@types/ember-mocha","@types/ember-qunit","@types/enzyme",
            "@types/istanbul","@types/jest","@types/mocha","@types/mock-fs","@types/proxyquire",
            "@types/sinon","@types/supertest","coveralls","ember-exam","ember-mocha","ember-qunit",
            "enzyme","istanbul","mock-fs","nock","nyc","proxyquire","supertest","ts-auto-mock",
            "ts-jest","vitest","@jest/**","@testing-library/**","@types/testing-library__**",
            "@vitest/**","chai**","jest**","mocha**","qunit**","should**","sinon**"
        ]}),
        "phpUnitTest" => json!({"matchPackageNames":[
            "behat/behat","brianium/paratest","facile-it/paraunit","mockery/mockery",
            "phpspec/prophecy","phpspec/prophecy-phpunit","phpspec/phpspec","phpunit/phpunit",
            "pestphp/**","php-mock/**"
        ]}),
        "jsTest" => json!({"extends":["packages:jsUnitTest"]}),
        "test" => json!({"extends":["packages:unitTest"]}),
        "unitTest" => json!({"extends":["packages:jsUnitTest","packages:phpUnitTest"]}),
        "postcss" => json!({"matchPackageNames":["postcss","postcss-**"]}),
        "mapbox" => json!({"matchPackageNames":["leaflet**","mapbox**"]}),
        "googleapis" => {
            json!({"matchDatasources":["npm"],"matchPackageNames":["@google-cloud/**","google-auth-library","googleapis"]})
        }
        "phpLinters" => {
            json!({"matchPackageNames":["friendsofphp/php-cs-fixer","squizlabs/php_codesniffer","symplify/easy-coding-standard"]})
        }
        "emberTemplateLint" => json!({"matchPackageNames":["ember-template-lint**"]}),
        "tslint" => json!({"matchPackageNames":["codelyzer",r"/\btslint\b/"]}),
        "linters" => json!({
            "extends":["packages:emberTemplateLint","packages:eslint","packages:phpLinters","packages:stylelint","packages:tslint"],
            "matchPackageNames":["@biomejs/**","@oxlint/**","oxfmt","oxlint","prettier","remark-lint","ruff","rumdl","standard"]
        }),
        _ => return None,
    })
}

pub(super) fn lookup(name: &str) -> Option<Value> {
    if let Some(id) = name.strip_prefix("monorepo:") {
        if let Some(patterns) = monorepo(id) {
            return Some(json!({"matchPackageNames": patterns}));
        }
        let sources = source_selector(id)?;
        return Some(json!({"matchSourceUrls": sources}));
    }
    if let Some(id) = name.strip_prefix("packages:") {
        return package_selector(id);
    }
    let id = name.strip_prefix("group:")?;
    let rule = if let Some(key) = id.strip_suffix("Monorepo") {
        monorepo(key).or_else(|| source_selector(key))?;
        json!({"extends":[format!("monorepo:{key}")],"groupName":format!("{key} monorepo"),"matchUpdateTypes":["digest","major","minor","patch"]})
    } else {
        match id {
            "allApollographql" => {
                json!({"extends":["packages:apollographql"],"groupName":"Apollo GraphQL packages"})
            }
            "vitePlus" => json!({"extends":["packages:vitePlus"],"groupName":"Vite+ packages"}),
            "remark" => {
                json!({"matchDatasources":["npm"],"matchSourceUrls":["https://github.com/remarkjs/**"],"groupName":"remark"})
            }
            "glimmer" => {
                json!({"matchPackageNames":["@glimmer/component","@glimmer/tracking"],"groupName":"Glimmer.js packages"})
            }
            "polymer" => {
                json!({"matchPackageNames":["@polymer/**"],"groupName":"polymer packages"})
            }
            "primer" => json!({"matchPackageNames":["@primer/**"],"groupName":"Primer packages"}),
            "socketio" => {
                json!({"matchPackageNames":["socket.io**"],"groupName":"socket.io packages"})
            }
            "fusionjs" => {
                json!({"matchPackageNames":["fusion-cli","fusion-core","fusion-test-utils","fusion-tokens","fusion-plugin-**","fusion-react**","fusion-apollo**"],"groupName":"Fusion.js packages"})
            }
            "definitelyTyped" => {
                json!({"matchPackageNames":["@types/**"],"groupName":"definitelyTyped"})
            }
            "boto" => {
                json!({"matchDatasources":["pypi"],"matchPackageNames":["boto3","botocore","s3transfer"],"groupName":"boto"})
            }
            "pnpm" => {
                json!({"matchDatasources":["docker","npm"],"matchPackageNames":["pnpm","ghcr.io/pnpm/pnpm"],"groupName":"pnpm packages"})
            }
            "codemirror" => {
                json!({"matchPackageNames":["@codemirror/**"],"groupName":"CodeMirror"})
            }
            "fortawesome" => {
                json!({"matchPackageNames":["@fortawesome/**"],"groupName":"Font Awesome"})
            }
            "commander" => {
                json!({"matchDatasources":["npm"],"matchPackageNames":["@commander-js/extra-typings","commander"],"groupName":"commander"})
            }
            "rubyOmniauth" => {
                json!({"matchDatasources":["rubygems"],"matchPackageNames":["omniauth**"],"groupName":"omniauth packages"})
            }
            "rubyOnRails" => {
                json!({"matchDatasources":["rubygems"],"matchPackageNames":["actioncable","actionmailbox","actionmailer","actionpack","actiontext","actionview","activejob","activemodel","activerecord","activestorage","activesupport","railties","rails"],"groupName":"Ruby on Rails packages"})
            }
            _ => {
                let selector = id.strip_suffix("NonMajor").unwrap_or(id);
                let label = match selector {
                    "jsTest" => "JS test packages",
                    "jsUnitTest" => "JS unit test packages",
                    "test" => "test packages",
                    "unitTest" => "unit test packages",
                    "linters" if id == selector => "linters",
                    "postcss" if id == selector => "postcss packages",
                    "googleapis" if id == selector => "googleapis packages",
                    _ => return None,
                };
                let mut rule =
                    json!({"extends":[format!("packages:{selector}")],"groupName":label});
                if id != selector {
                    rule["matchUpdateTypes"] = json!(["minor", "patch"]);
                }
                rule
            }
        }
    };
    Some(json!({"packageRules":[rule]}))
}
