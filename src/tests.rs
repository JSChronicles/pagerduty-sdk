use super::*;
use std::{
    io::{Read, Write},
    net::TcpListener,
    thread,
    time::Duration,
};

const TOKEN: &str = "fixture-only";

fn fixture(
    client: Client,
    responses: Vec<&'static str>,
) -> (Client, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let client = client.local(listener.local_addr().unwrap());
    let server = thread::spawn(move || {
        let mut requests = Vec::new();
        for reply in responses {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut data = Vec::new();
            loop {
                let mut buf = [0; 1024];
                let n = stream.read(&mut buf).unwrap();
                assert!(n > 0 && data.len() < 16384);
                data.extend_from_slice(&buf[..n]);
                if let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") {
                    let headers = std::str::from_utf8(&data[..end]).unwrap();
                    let length = headers
                        .lines()
                        .find_map(|line| line.strip_prefix("content-length: "))
                        .map(|s| s.parse::<usize>().unwrap())
                        .unwrap_or(0);
                    if data.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            requests.push(String::from_utf8(data).unwrap());
            let (headers, body) = reply.split_once('|').unwrap();
            write!(stream, "HTTP/1.1 {headers}\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len()).unwrap();
        }
        requests
    });
    (client, server)
}

fn us() -> Client {
    Client::new(TOKEN).unwrap()
}

#[tokio::test]
async fn custom_origin_retries_and_pages_ignore_foreign_destinations() {
    let config = ClientConfig::default().read_retries(1, Duration::ZERO);
    let origin = "https://api.example.org:8443/";
    for (client, auth) in [
        (
            config.token(TOKEN, Endpoint::custom(origin).unwrap()),
            "Token token=fixture-only",
        ),
        (
            config.bearer(TOKEN, Endpoint::custom(origin).unwrap()),
            "Bearer fixture-only",
        ),
    ] {
        let (client, server) = fixture(
            client.unwrap(),
            vec![
                "503 Unavailable\r\nRetry-After: 0\r\nLocation: http://127.0.0.1:1/other|{}",
                "200 OK\r\nLink: <http://127.0.0.1:1/other>; rel=next|{\"users\":[1],\"next_cursor\":\"http://127.0.0.1:1/other?a=b&c=d\"}",
                r#"200 OK|{"users":[2],"next":"http://127.0.0.1:1/other"}"#,
                "307 Temporary Redirect\r\nLocation: http://127.0.0.1:1/other|",
            ],
        );
        let users = client
            .rest()
            .list_users()
            .all::<u32>("users")
            .await
            .unwrap();
        assert_eq!(users, [1, 2]);
        assert!(matches!(
            client.users().list().await,
            Err(Error::Api { status: 307, .. })
        ));
        let requests = server.join().unwrap();
        assert!(requests[0].starts_with("GET /users HTTP"));
        assert_eq!(requests[0], requests[1]);
        assert!(requests[2].starts_with(
            "GET /users?cursor=http%3A%2F%2F127.0.0.1%3A1%2Fother%3Fa%3Db%26c%3Dd HTTP"
        ));
        for request in requests {
            assert!(request.contains(&format!("authorization: {auth}\r\n")));
            assert!(request.contains(&format!(
                "host: {}\r\n",
                client.origin.strip_prefix("http://").unwrap()
            )));
        }
    }
}

#[tokio::test]
async fn search_paginates_with_server_limit_and_escaped_query() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"200 OK|{"users":[{"id":"P1","email":"a@example.org"}],"limit":1,"offset":0,"more":true}"#,
            r#"200 OK|{"users":[{"id":"P2","role":"user","custom":42}],"limit":1,"offset":1,"more":false}"#,
        ],
    );
    let users = client.users().search("a+b &").await.unwrap();
    assert_eq!(users.len(), 2);
    assert_eq!(users[0].id, "P1");
    assert_eq!(users[1].extra["custom"], 42);
    for (offset, data) in server.join().unwrap().iter().enumerate() {
        assert!(data.starts_with(&format!(
            "GET /users?offset={offset}&limit=100&query=a%2Bb+%26 HTTP/1.1"
        )));
        assert!(data.contains("authorization: Token token=fixture-only\r\n"));
        assert!(data.contains("accept: application/vnd.pagerduty+json;version=2\r\n"));
    }
}

#[tokio::test]
async fn lookup_and_explicit_delete_use_the_same_id() {
    let (client, server) = fixture(
        Client::with_bearer(TOKEN, Endpoint::Eu).unwrap(),
        vec![
            r#"200 OK|{"user":{"id":"P1","name":"Example"}}"#,
            "204 No Content|",
        ],
    );
    let user = client.users().get("P1").await.unwrap();
    client.users().delete(&user.id).await.unwrap();
    let req = server.join().unwrap();
    assert!(req[0].starts_with("GET /users/P1 HTTP"));
    assert!(req[1].starts_with("DELETE /users/P1 HTTP"));
    assert!(
        req.iter()
            .all(|r| r.contains("authorization: Bearer fixture-only\r\n"))
    );
}

#[tokio::test]
async fn rejected_deletion_keeps_status_without_leaking_response_data() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"400 Bad Request|{"error":{"code":2001,"message":"fixture-only"}}"#,
            "429 Too Many Requests\r\nRetry-After: 12|",
            "200 OK|{}",
        ],
    );
    let error = client.users().delete("P1").await.unwrap_err();
    assert!(matches!(
        error,
        Error::Api {
            status: 400,
            code: Some(2001),
            ..
        }
    ));
    assert!(!format!("{error:?} {error}").contains(TOKEN));
    assert!(matches!(client.users().delete("P2").await,
        Err(Error::Api { status:429, retry_after:Some(t), .. }) if t == Duration::from_secs(12)));
    assert!(matches!(
        client.users().delete("P3").await,
        Err(Error::InvalidResponse(_))
    ));
    let requests = server.join().unwrap();
    assert!(requests[2].starts_with("DELETE /users/P3 "));
}

#[tokio::test]
async fn rejects_malformed_pages_and_mismatched_users() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"200 OK|{"users":[],"offset":0,"limit":0,"more":true}"#,
            r#"200 OK|{"users":[],"offset":0}"#,
            r#"200 OK|{"user":{"id":"P2"}}"#,
            "302 Found\r\nLocation: /unexpected|",
        ],
    );
    assert!(matches!(
        client.users().list().await,
        Err(Error::InvalidResponse(_))
    ));
    assert!(matches!(
        client.users().page(0, 10).await,
        Err(Error::InvalidResponse(_))
    ));
    assert!(matches!(
        client.users().get("P1").await,
        Err(Error::InvalidResponse(_))
    ));
    assert!(matches!(
        client.users().get("P1").await,
        Err(Error::Api { status: 302, .. })
    ));
    server.join().unwrap();
}

#[tokio::test]
async fn lists_related_resources() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"200 OK|{"teams":[{"id":"T1","name":"Ops"}],"offset":0,"more":false}"#,
            r#"200 OK|{"services":[{"id":"S1","name":"Web"}],"offset":0,"more":false}"#,
            r#"200 OK|{"escalation_policies":[{"id":"E1","name":"Primary"}],"offset":0,"more":false}"#,
        ],
    );
    assert_eq!(client.teams().list().await.unwrap()[0].name, "Ops");
    assert_eq!(client.services().list().await.unwrap()[0].id, "S1");
    assert_eq!(
        client.escalation_policies().list().await.unwrap()[0].name,
        "Primary"
    );
    for (req, name) in
        server
            .join()
            .unwrap()
            .iter()
            .zip(["teams", "services", "escalation_policies"])
    {
        assert!(req.starts_with(&format!("GET /{name}?")));
    }
}

#[tokio::test]
async fn rejects_bad_inputs_before_sending() {
    for token in ["", " ", "a\r\nb"] {
        assert!(matches!(Client::new(token), Err(Error::InvalidToken)));
    }
    let (client, server) = fixture(us(), vec![]);
    for id in ["", "..", "P1/other", "P1?x", "P1%2F", " P1"] {
        assert!(matches!(
            client.users().delete(id).await,
            Err(Error::InvalidId)
        ));
    }
    for limit in [0, 101] {
        assert!(matches!(
            client.users().page(0, limit).await,
            Err(Error::InvalidLimit)
        ));
    }
    assert!(server.join().unwrap().is_empty());
}

#[tokio::test]
async fn scim_filter_follows_actual_page_size_and_preserves_attributes() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"200 OK|{"startIndex":1,"itemsPerPage":1,"totalResults":2,"Resources":[{"id":"S1","userName":"a+b@example.org","active":false}]}"#,
            r#"200 OK|{"startIndex":2,"itemsPerPage":1,"totalResults":2,"Resources":[{"id":"S2","externalId":"x","roles":[]}]}"#,
        ],
    );
    let users = client
        .scim()
        .users()
        .filter(r#"userName eq "a+b@example.org""#)
        .await
        .unwrap();
    assert_eq!(users[0].user_name.as_deref(), Some("a+b@example.org"));
    assert_eq!(users[0].active, Some(false));
    assert_eq!(users[1].external_id.as_deref(), Some("x"));
    assert!(users[1].extra["roles"].is_array());
    for (index, request) in server.join().unwrap().iter().enumerate() {
        assert!(request.starts_with(&format!("GET /scim/v2/Users?startIndex={}&count=100&filter=userName+eq+%22a%2Bb%40example.org%22 HTTP",index+1)));
        assert!(request.contains("authorization: Token token=fixture-only\r\n"));
        assert!(request.contains("accept: application/scim+json\r\n"));
        assert!(request.contains("content-type: application/scim+json\r\n"));
    }
}

#[tokio::test]
async fn accept_follows_the_operation_even_when_the_url_version_differs() {
    let (client, server) = fixture(us(), vec!["200 OK|{}"; 5]);
    client.rest().list_schedules().send().await.unwrap();
    client.typed().list_schedules_v3().send().await.unwrap();
    client
        .rest()
        .list_schedules_audit_records_v3("S1")
        .send()
        .await
        .unwrap();
    client.rest().get_templates().send().await.unwrap();
    client
        .typed()
        .list_webhook_subscriptions()
        .send()
        .await
        .unwrap();

    let v2 = "application/vnd.pagerduty+json;version=2";
    let requests = server.join().unwrap();
    for (request, expected) in requests.iter().zip([v2, "*/*", v2, "*/*", v2]) {
        let values: Vec<_> = request
            .lines()
            .filter_map(|line| line.strip_prefix("accept: "))
            .collect();
        assert_eq!(values, [expected], "{}", request.lines().next().unwrap());
    }
}

#[tokio::test]
async fn scim_and_rest_share_credentials_but_use_distinct_routes() {
    let (client, server) = fixture(
        Client::with_bearer(TOKEN, Endpoint::Eu).unwrap(),
        vec![
            r#"200 OK|{"startIndex":1,"totalResults":1,"Resources":[{"id":"S1"}]}"#,
            r#"200 OK|{"id":"S1","displayName":"Pat"}"#,
            "204 No Content|",
            r#"200 OK|{"user":{"id":"P1"}}"#,
        ],
    );
    let users = client.scim().users();
    let listed = users.list().await.unwrap();
    let user = users.get(&listed[0].id).await.unwrap();
    assert_eq!(user.display_name.as_deref(), Some("Pat"));
    users.delete(&user.id).await.unwrap();
    client.users().get("P1").await.unwrap();
    let requests = server.join().unwrap();
    assert!(requests[0].starts_with("GET /scim/v2/Users?startIndex=1&count=100 HTTP"));
    assert!(requests[1].starts_with("GET /scim/v2/Users/S1 HTTP"));
    assert!(requests[2].starts_with("DELETE /scim/v2/Users/S1 HTTP"));
    assert!(requests[3].starts_with("GET /users/P1 HTTP"));
    assert!(requests[3].contains("accept: application/vnd.pagerduty+json;version=2"));
    assert!(
        requests
            .iter()
            .all(|r| r.contains("authorization: Bearer fixture-only"))
    );
}

#[tokio::test]
async fn scim_validates_pages_ids_and_deletion_responses() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"200 OK|{"startIndex":1,"totalResults":0}"#,
            r#"200 OK|{"startIndex":1,"totalResults":2,"Resources":[]}"#,
            r#"200 OK|{"startIndex":1,"totalResults":2,"Resources":[{"id":"S1"}]}"#,
            r#"200 OK|{"id":"other"}"#,
            "200 OK|{}",
            "429 Too Many Requests\r\nRetry-After: 12|{\"detail\":\"fixture-only\"}",
        ],
    );
    let users = client.scim().users();
    assert!(matches!(
        users.page(0, 1).await,
        Err(Error::InvalidStartIndex)
    ));
    assert!(matches!(users.page(1, 101).await, Err(Error::InvalidLimit)));
    assert!(matches!(users.delete("../S1").await, Err(Error::InvalidId)));
    assert!(users.list().await.unwrap().is_empty());
    assert!(matches!(users.list().await, Err(Error::InvalidResponse(_))));
    assert!(matches!(
        users.page(2, 1).await,
        Err(Error::InvalidResponse(_))
    ));
    assert!(matches!(
        users.get("S1").await,
        Err(Error::InvalidResponse(_))
    ));
    assert!(matches!(
        users.delete("S1").await,
        Err(Error::InvalidResponse(_))
    ));
    let error = users.delete("S1").await.unwrap_err();
    assert!(
        matches!(error, Error::ScimApi {status:429,retry_after:Some(delay)} if delay == Duration::from_secs(12))
    );
    assert!(!format!("{error:?} {error}").contains(TOKEN));
    server.join().unwrap();
}

fn request_body(request: &str) -> serde_json::Value {
    serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[tokio::test]
async fn rest_requests_encode_parameters_and_handle_writes() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"200 OK|{"incidents":[]}"#,
            "200 OK|{}",
            r#"201 Created|{"incident":{"id":"P1"}}"#,
            "202 Accepted|{}",
            "204 No Content|",
            r#"403 Forbidden|{"error":{"code":123}}"#,
        ],
    );
    let rest = client.rest();
    assert!(matches!(
        rest.get_incident("..").send().await,
        Err(Error::InvalidId)
    ));
    let page = rest
        .list_incidents()
        .query(&[("statuses[]", "triggered"), ("statuses[]", "acknowledged")])
        .send()
        .await
        .unwrap();
    assert!(page["incidents"].is_array());
    rest.get_incident_alert("P1", "a/b?#").send().await.unwrap();
    let body = serde_json::json!({"incident":{"title":"Example"}});
    let created = rest
        .create_incident()
        .from_email("a@example.org")
        .json(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(created["incident"]["id"], "P1");
    rest.upload_enrichment_csv("S1")
        .csv("id,name\n1,example")
        .send()
        .await
        .unwrap();
    assert!(rest.delete_user("P1").send().await.unwrap().is_null());
    assert!(matches!(
        rest.update_user("P1").json(&body).send().await,
        Err(Error::Api {
            status: 403,
            code: Some(123),
            ..
        })
    ));
    let requests = server.join().unwrap();
    assert!(
        requests[0].starts_with(
            "GET /incidents?statuses%5B%5D=triggered&statuses%5B%5D=acknowledged HTTP"
        )
    );
    assert!(requests[1].starts_with("GET /incidents/P1/alerts/a%2Fb%3F%23 HTTP"));
    assert!(requests[2].contains("from: a@example.org\r\n"));
    assert_eq!(request_body(&requests[2]), body);
    assert!(requests[3].contains("content-type: text/csv\r\n"));
    assert!(requests[3].ends_with("id,name\n1,example"));
    assert!(
        requests
            .iter()
            .all(|r| r.contains("authorization: Token token=fixture-only"))
    );
}

#[tokio::test]
async fn events_send_actions_and_changes_without_rest_credentials() {
    let accepted = r#"202 Accepted|{"status":"success","dedup_key":"job"}"#;
    let (local, server) = fixture(
        us(),
        vec![
            accepted,
            accepted,
            accepted,
            r#"202 Accepted|{"status":"success"}"#,
            "429 Too Many Requests\r\nRetry-After: 5|{\"message\":\"fixture-only\"}",
            "200 OK|{}",
        ],
    );
    let mut events = EventsClient::with_region(TOKEN, Region::Eu).unwrap();
    assert_eq!(events.origin, "https://events.eu.pagerduty.com");
    events.origin = local.origin;
    assert!(matches!(events.resolve("").await, Err(Error::InvalidEvent)));
    let mut alert = Alert::new("Job failed", "worker", Severity::Critical);
    alert.custom_details.insert("attempt".into(), 3.into());
    alert.links.push(EventLink {
        href: "https://example.org".into(),
        text: None,
    });
    let key = events.trigger(&alert).await.unwrap().dedup_key.unwrap();
    events.acknowledge(&key).await.unwrap();
    events.resolve(&key).await.unwrap();
    events.change(&Change::new("Deploy")).await.unwrap();
    let error = events.trigger(&alert).await.unwrap_err();
    assert!(matches!(error,Error::Api{status:429,retry_after:Some(d),..} if d.as_secs()==5));
    assert!(!format!("{error:?} {error}").contains(TOKEN));
    assert!(matches!(
        events.resolve(&key).await,
        Err(Error::InvalidResponse(_))
    ));
    let requests = server.join().unwrap();
    for request in &requests {
        assert!(!request.contains("authorization:"));
        assert_eq!(request_body(request)["routing_key"], TOKEN);
    }
    for (request, action) in requests.iter().zip(["trigger", "acknowledge", "resolve"]) {
        assert!(request.starts_with("POST /v2/enqueue HTTP"));
        let body = request_body(request);
        assert_eq!(body["event_action"], action);
        if action == "trigger" {
            assert_eq!(body["payload"]["severity"], "critical");
            assert_eq!(body["payload"]["custom_details"]["attempt"], 3);
            assert_eq!(body["links"][0]["href"], "https://example.org");
            assert!(body.get("dedup_key").is_none());
        } else {
            assert_eq!(body["dedup_key"], "job");
            assert!(body.get("payload").is_none());
        }
    }
    assert!(requests[3].starts_with("POST /v2/change/enqueue HTTP"));
    let change = request_body(&requests[3]);
    assert_eq!(change["payload"]["summary"], "Deploy");
    assert!(change.get("event_action").is_none());
}

#[tokio::test]
async fn typed_collections_keep_filters_and_follow_both_paging_styles() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"200 OK|{"incidents":[{"id":"I1","status":"triggered","other":true}],"offset":0,"limit":1,"more":true}"#,
            r#"200 OK|{"incidents":[{"id":"I2","title":"Alert"}],"offset":1,"limit":1,"more":false}"#,
            r#"200 OK|{"records":[{}],"next_cursor":"a+b="}"#,
            r#"200 OK|{"records":[{}],"next_cursor":null}"#,
            r#"200 OK|{"records":[],"next_cursor":"again"}"#,
            r#"200 OK|{"records":[],"next_cursor":"again"}"#,
        ],
    );
    let incidents = client
        .incidents()
        .list()
        .status(IncidentStatus::Triggered)
        .service("P1")
        .send()
        .await
        .unwrap();
    assert_eq!(incidents[0].status, Some(IncidentStatus::Triggered));
    assert_eq!(incidents[0].extra["other"], true);
    assert_eq!(incidents[1].title.as_deref(), Some("Alert"));
    let records = client
        .typed()
        .list_audit_records()
        .query(&[("limit", 1)])
        .all()
        .await
        .unwrap();
    assert_eq!(records.len(), 2);
    assert!(matches!(
        client.typed().list_audit_records().all().await,
        Err(Error::InvalidResponse(_))
    ));
    assert!(matches!(
        client.typed().create_service().all().await,
        Err(Error::InvalidCollection)
    ));
    let requests = server.join().unwrap();
    assert!(requests[1].contains("statuses%5B%5D=triggered&service_ids%5B%5D=P1&offset=1 HTTP"));
    assert!(requests[3].contains("limit=1&cursor=a%2Bb%3D HTTP"));
}

#[tokio::test]
async fn typed_writes_and_enrichment_csv_match_wire_format() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"201 Created|{"incident":{"id":"I1"}}"#,
            r#"201 Created|{"schema":{"id":"S1"}}"#,
            "202 Accepted|{}",
        ],
    );
    let body = CreateIncidentBody::new("Example", "P1");
    let result = client
        .typed()
        .create_incident()
        .from_email("a@example.org")
        .body(&body)
        .send()
        .await
        .unwrap();
    assert_eq!(result.incident.unwrap().id.as_deref(), Some("I1"));
    let schema = models::CreateEnrichmentSchemaBody::default()
        .with_integration_type("CSV")
        .with_name("Example")
        .with_fields(vec![
            models::CreateEnrichmentSchemaBodyFieldsItem::default()
                .with_name("Application")
                .with_type("query"),
            models::CreateEnrichmentSchemaBodyFieldsItem::default()
                .with_name("Team")
                .with_type("enriched"),
        ]);
    client
        .typed()
        .create_enrichment_schema()
        .body(&schema)
        .send()
        .await
        .unwrap();
    client
        .rest()
        .create_enrichment_schema()
        .query(&[("filename", "test file.csv")])
        .csv("Application,Team\napp,ops")
        .send()
        .await
        .unwrap();
    let req = server.join().unwrap();
    assert_eq!(
        request_body(&req[0]),
        serde_json::json!({"incident":{"title":"Example","type":"incident","service":{"id":"P1","type":"service_reference"}}})
    );
    assert_eq!(request_body(&req[1])["fields"][0]["type"], "query");
    assert!(req[2].starts_with("POST /enrichment/schemas?filename=test+file.csv HTTP"));
    assert!(req[2].contains("content-type: text/csv"));
    let service = serde_json::to_value(CreateServiceBody::new("Example", "P1")).unwrap();
    assert_eq!(service["service"]["escalation_policy"]["id"], "P1");
    let schedule = serde_json::to_value(CreateScheduleBody::new("On-call", "UTC", vec![])).unwrap();
    assert_eq!(schedule["schedule"]["time_zone"], "UTC");
}

#[tokio::test]
async fn invalid_retry_after_does_not_replay_reads() {
    for response in [
        "429 Too Many Requests\r\nRetry-After: 0\r\nRetry-After: 600|{}",
        "429 Too Many Requests\r\nRetry-After: +0|{}",
    ] {
        let cfg = ClientConfig::default().read_retries(1, Duration::from_secs(1));
        let (client, server) = fixture(cfg.bearer(TOKEN, Endpoint::Us).unwrap(), vec![response]);
        let error = client.users().list().await.unwrap_err();
        assert!(
            matches!(
                error,
                Error::Api {
                    status: 429,
                    retry_after: None,
                    ..
                }
            ),
            "{error:?}"
        );
        assert_eq!(server.join().unwrap().len(), 1);
    }
}

#[tokio::test]
async fn configured_retries_are_bounded_and_never_repeat_writes() {
    let cfg = ClientConfig::default()
        .user_agent("test-agent")
        .unwrap()
        .timeout(Duration::from_secs(4))
        .read_retries(1, Duration::from_secs(1));
    let limited = "429 Too Many Requests\r\nRetry-After: 0|{}";
    let (client, server) = fixture(
        cfg.bearer(TOKEN, Endpoint::Us).unwrap(),
        vec![
            limited,
            "200 OK|{}",
            limited,
            limited,
            "503 Unavailable\r\nRetry-After: 60|{}",
            limited,
            limited,
        ],
    );
    client.rest().list_incidents().send().await.unwrap();
    let failure = client
        .rest()
        .list_incidents()
        .send()
        .await
        .unwrap_err()
        .api_failure()
        .unwrap();
    assert_eq!(failure.kind, FailureKind::RateLimit);
    let failure = client
        .scim()
        .schemas()
        .await
        .unwrap_err()
        .api_failure()
        .unwrap();
    assert_eq!(failure.retry_after, Some(Duration::from_secs(60)));
    assert_eq!(failure.kind, FailureKind::Server);
    assert!(matches!(
        client.users().delete("P1").await,
        Err(Error::Api { status: 429, .. })
    ));
    assert!(matches!(
        client.rest().create_incident().send().await,
        Err(Error::Api { status: 429, .. })
    ));
    let requests = server.join().unwrap();
    assert!(
        requests
            .iter()
            .all(|r| r.contains("user-agent: test-agent"))
    );
    assert!(requests[6].starts_with("POST "));
}

#[tokio::test]
async fn scim_provisioning_and_discovery_use_versioned_paths() {
    let (client, server) = fixture(
        us(),
        vec![
            r#"201 Created|{"id":"S1"}"#,
            "204 No Content|",
            r#"200 OK|{"id":"S1"}"#,
            "200 OK|{}",
            "200 OK|{}",
            "200 OK|{}",
            "200 OK|{}",
        ],
    );
    let users = client.scim().users();
    let profile = ScimProfile::new("test@example.org", "Test")
        .role("user")
        .license("L1");
    let user = users.create(&profile).await.unwrap();
    assert!(users.update(&user.id, &profile).await.unwrap().is_none());
    assert!(matches!(
        users.patch("S1", &[]).await,
        Err(Error::EmptyPatch)
    ));
    users
        .patch(
            "S1",
            &[ScimPatch::Replace {
                path: Some("displayName".into()),
                value: "New".into(),
            }],
        )
        .await
        .unwrap();
    let scim = client.scim();
    scim.service_provider_config().await.unwrap();
    scim.resource_types().await.unwrap();
    scim.schemas().await.unwrap();
    scim.schema("urn:ietf:params:scim:schemas:core:2.0:User")
        .await
        .unwrap();
    let req = server.join().unwrap();
    assert!(req[0].starts_with("POST /scim/v2/Users HTTP"));
    assert_eq!(request_body(&req[0])["roles"][0]["primary"], true);
    assert!(req[1].starts_with("PUT /scim/v2/Users/S1 HTTP"));
    assert!(req[2].starts_with("PATCH /scim/v2/Users/S1 HTTP"));
    assert_eq!(request_body(&req[2])["Operations"][0]["op"], "replace");
    for (request, path) in req[3..].iter().zip([
        "ServiceProviderConfig",
        "ResourceTypes",
        "Schemas",
        "Schemas/urn:ietf:params:scim:schemas:core:2.0:User",
    ]) {
        assert!(request.starts_with(&format!("GET /scim/v2/{path} HTTP")));
    }
}

#[tokio::test]
async fn http_date_retry_after_is_parsed_without_retrying_by_default() {
    let (client, server) = fixture(
        us(),
        vec!["429 Too Many Requests\r\nRetry-After: Sun, 06 Nov 1994 08:49:37 GMT|{}"],
    );
    let failure = client
        .users()
        .list()
        .await
        .unwrap_err()
        .api_failure()
        .unwrap();
    assert_eq!(failure.retry_after, Some(Duration::ZERO));
    assert_eq!(server.join().unwrap().len(), 1);
}
