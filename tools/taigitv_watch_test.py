"""Site parsing, comparison, mocked issue publication and capture refresh for taigitv_watch."""

import json
from unittest.mock import Mock

import pytest
import taigitv_watch as watch


def entry(number, title="盜本壘", pn=("tō-pún-luí",), zh="盜本壘", tags=((52, "體育"),)):
    return {
        "id": number,
        "title": title,
        "pn": list(pn),
        "zh": zh,
        "tags": [{"id": key, "title": name} for key, name in tags],
    }


def card(item):
    # Markup of https://www.taigitv.org.tw/taigi-words on 2026-12-25.
    readings = "".join(
        f'<p class="eng mb-1">\n <span class="">{reading} </span>\n'
        '<a class="taigi-words-voice-player" title="播放讀音"><i class="fa"></i></a></p>'
        for reading in item["pn"]
    )
    tags = "".join(
        f'<b><a href=" {watch.LIST_URL}/tag/{tag["id"]}"\n title="#{tag["title"]}">'
        f"#{tag['title']}</a></b>"
        for tag in reversed(item["tags"])
    )
    return (
        f'{watch.CARD}\n<div class="h3"><a href="{watch.LIST_URL}/{item["id"]}" '
        f'title="{item["title"]}">{item["title"]}</a></div>'
        f'<div class="row"><div class="col-4 pr-0">音讀：</div><div class="col-8">{readings}</div></div>'
        '<div class="row"><div class="col-4 pr-0">對應華語：</div>\n<div class="col-8 pl-0">'
        f'<span class="">{item["zh"]}</span></div></div><div class="pop-tag">{tags}</div></div>'
    )


def site(items, size=2):
    """Pages of the list, newest first, as {page number: HTML}."""
    items = sorted(items, key=lambda item: -item["id"])
    chunks = [items[start : start + size] for start in range(0, len(items), size)]
    pager = "".join(
        f'<a href="http://www.taigitv.org.tw/taigi-words?page={number}">{number}</a>'
        for number in range(2, len(chunks) + 1)
    )
    return {
        number: "<main>" + "".join(map(card, chunk)) + f'<nav class="pag-nav">{pager}</nav>'
        for number, chunk in enumerate(chunks, 1)
    }


@pytest.fixture(autouse=True)
def no_pause(monkeypatch):
    monkeypatch.setattr(watch.time, "sleep", lambda _: None)


def test_fetch_reads_every_page_in_the_capture_format():
    # 洋刺波 (ID 777) carries a trailing space on the site and in the capture.
    items = [entry(3), entry(4), entry(7, "洋刺波 ")]
    items[1] = entry(4, "A&amp;B", ("a", "b"), "x", ((9, "九"), (52, "體育")))
    expected = [items[0], entry(4, "A&B", ("a", "b"), "x", ((9, "九"), (52, "體育"))), items[2]]
    assert watch.fetch(site(items).__getitem__) == expected


def test_fetch_fails_instead_of_returning_an_incomplete_list():
    pages = site([entry(number) for number in range(1, 7)])
    with pytest.raises(ValueError, match="Page 2 of 3 has 0 words"):
        watch.fetch({**pages, 2: watch.PAGER}.__getitem__)
    with pytest.raises(ValueError, match="Page 2 of 3 has 1 words"):
        watch.fetch({**pages, 2: site([entry(4)])[1]}.__getitem__)
    with pytest.raises(ValueError, match="No words or page links"):
        watch.fetch({1: watch.PAGER}.__getitem__)
    with pytest.raises(ValueError, match="layout has changed"):
        watch.parse_page(card(entry(1)).replace('class="eng', 'class="reading') + watch.PAGER)
    with pytest.raises(ValueError, match="cut off"):
        watch.parse_page(card(entry(1))[:-60])


def test_fetch_fails_when_the_list_moves_while_it_is_read():
    before = [entry(number) for number in range(1, 9)]
    # Seven words fill as many pages as eight, and page 1 stays the same.
    removed = [item for item in before if item["id"] != 5]
    for after in ([*before, entry(9)], removed):
        # Pages 1, last and 2 are read before the change, the rest after it.
        old, new = site(before), site(after)
        reads = iter([old[1], old[4], old[2], new[3], new[4], new[1]])
        with pytest.raises(ValueError, match="changed while it was read"):
            watch.fetch(lambda _, reads=reads: next(reads))


def test_download_retries_then_gives_up(monkeypatch):
    response = Mock()
    response.__enter__ = lambda _: Mock(read=lambda: "好".encode())
    response.__exit__ = lambda *_: False
    monkeypatch.setattr(
        watch.urllib.request, "urlopen", Mock(side_effect=[TimeoutError("slow"), response])
    )
    assert watch.download(1) == "好"
    refused = Mock(side_effect=OSError("refused"))
    monkeypatch.setattr(watch.urllib.request, "urlopen", refused)
    with pytest.raises(OSError, match="refused"):
        watch.download(1)
    assert refused.call_count == watch.ATTEMPTS


def capture():
    return [entry(number) for number in range(1, 11)]


def changes():
    after = capture()[1:]
    after[0] = entry(2, pn=("tō-pun-luí",))
    after[1] = entry(3, tags=((1, "新"),))
    after.append(entry(11, "K*書", ("khè-su",), "唸書"))
    return watch.compare(capture(), after)


def test_report_lists_every_kind_of_change():
    assert watch.sections(watch.compare(capture(), capture())) == []
    assert watch.sections(changes()) == [
        ("增加的詞（1）", ["K*書 khè-su（華語：唸書）"]),
        ("刪掉的詞（1）", ["盜本壘 tō-pún-luí"]),
        ("修改的詞（1）", ["盜本壘：音讀 tō-pún-luí → tō-pun-luí"]),
        ("其他改變", ["標籤改 1 項"]),
    ]


def test_compare_refuses_a_change_of_over_half_the_capture():
    blank = [{**item, "pn": []} for item in capture()]
    with pytest.raises(ValueError, match="site layout has probably changed"):
        watch.compare(capture(), blank)


def test_discord_payload_is_the_changes_and_the_issue_link():
    [embed] = watch.discord_payload(changes(), "example/repo", 7)["embeds"]
    assert embed["title"] == watch.ANNOUNCEMENT
    assert embed["description"] == (
        "**增加的詞（1）**\n• K\\*書 khè-su（華語：唸書）\n\n"
        "**刪掉的詞（1）**\n• 盜本壘 tō-pún-luí\n\n"
        "**修改的詞（1）**\n• 盜本壘：音讀 tō-pún-luí → tō-pun-luí\n\n"
        "**其他改變**\n• 標籤改 1 項\n\n"
        "[Issue #7](https://github.com/example/repo/issues/7)"
    )


def test_publish_creates_updates_and_never_repeats(monkeypatch):
    def publish(difference, *answers):
        api = Mock(side_effect=answers)
        monkeypatch.setattr(watch, "github", api)
        number = watch.publish(difference, "example/repo", artifact_url="a", run_url="r")
        return number, api

    def issue(body, **extra):
        return {"number": 5, "title": watch.TITLE, "body": body, **extra}

    number, api = publish(changes(), [[issue("", pull_request={})]], {"number": 5})
    assert number == 5
    body = api.call_args.kwargs["payload"]["body"]
    assert "- K&#42;書 khè&#45;su（華語：唸書）" in body and "](a)" in body and "](r)" in body
    assert publish(changes(), [[issue(body)]])[0] is None
    number, api = publish(changes(), [[issue("older changes")]], {})
    assert number == 5 and api.call_args.args[0].endswith("/issues/5")
    number, api = publish(watch.compare(capture(), capture()))
    assert number is None and not api.called


def test_committed_capture_has_the_written_format():
    # `make dict` must build the file that `adopt` replaces.
    config = watch.CAPTURE.parents[2] / "config.yaml"
    assert "\ninput_path: data/raw/taigitv.json\n" in config.read_text(encoding="utf-8")
    text = watch.CAPTURE.read_text(encoding="utf-8")
    entries = json.loads(text)
    assert json.dumps(entries, ensure_ascii=False, indent=1) == text.rstrip("\n")
    assert entries == sorted(entries, key=lambda item: item["id"])
    assert all(list(item) == ["id", "title", "pn", "zh", "tags"] for item in entries)


def test_publish_command_tells_the_workflow_what_to_run(monkeypatch, tmp_path):
    report, output = tmp_path / "report.json", tmp_path / "output"
    command = ["taigitv_watch.py", "publish", str(report), "--repo", "example/repo"]
    command += ["--artifact-url", "a", "--run-url", "r", "--github-output", str(output)]
    monkeypatch.setattr("sys.argv", command)
    for difference, number, written in (
        (changes(), 5, "changed=true\nnew_data_issue=5\n"),
        # Already in the issue: nothing to post, but the refresh may still be due.
        (changes(), None, "changed=true\n"),
        (watch.compare(capture(), capture()), None, "changed=false\n"),
    ):
        report.write_text(json.dumps(difference), encoding="utf-8")
        output.write_text("", encoding="utf-8")
        monkeypatch.setattr(watch, "publish", Mock(return_value=number))
        watch.main()
        assert output.read_text(encoding="utf-8") == written


def test_adopt_replaces_the_capture_and_its_recorded_time(monkeypatch, tmp_path):
    # The real SOURCES.md, so a reworded capture line fails here and not in the workflow.
    before = watch.SOURCES.read_text(encoding="utf-8")
    sources, committed = tmp_path / "SOURCES.md", tmp_path / "taigitv.json"
    sources.write_text(before, encoding="utf-8")
    (tmp_path / "scrape-20270102T030405Z.json").write_text("[]", encoding="utf-8")
    monkeypatch.setattr(watch, "SOURCES", sources)
    monkeypatch.setattr(watch, "CAPTURE", committed)
    watch.adopt(tmp_path)
    assert committed.read_text(encoding="utf-8") == "[]"
    after = sources.read_text(encoding="utf-8")
    [line] = set(after.split("\n")) - set(before.split("\n"))
    assert line == "- **Captured**: `data/raw/taigitv.json` → 2027-01-02 03:04 UTC"
    assert len(after.split("\n")) == len(before.split("\n"))
