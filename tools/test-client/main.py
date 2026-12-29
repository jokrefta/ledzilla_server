#!/usr/bin/env python3
# ruff: noqa: UP032
"""
Some tests for the ledzilla server. Not 100% automated - some manual inspection is
required to ensure proper output. For instance, I need to watch the display
in real time as it cycles through drawing the different test cases, to ensure it looks
correct. Generally nowadays I comment out all the test cases except the new ones I'm adding
so I don't have to cycle through all the ones that I know work.
"""


import copy
import random
import traceback
from collections.abc import Callable
from pathlib import Path
from time import sleep

import requests
import termcolor

SERVER_ROOT = "http://127.0.0.1:8080/"
API_ROOT = SERVER_ROOT + "api/"

CURRENT_DIR = Path(__file__).parent.resolve()
ROOT_DIR = CURRENT_DIR.parent.parent.resolve()

CLIENT_HEADER = "Ledzilla-Client-ID"
CLIENT_ID = "test-client-" + str(random.randrange(100_000))

def get_empty_state_json():
    return {"components": []}

def assert_get_info():
    print("Sending GET /info")
    resp = requests.get(API_ROOT + "info")
    print("  Response [{}]: {}".format(resp.status_code, resp.text)) 
    assert 200 == resp.status_code

def assert_get_fonts():
    print("Sending GET /info")
    resp = requests.get(API_ROOT + "info")
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    assert 200 == resp.status_code
    return resp.json()["available_fonts"]

def assert_get_last_client():
    print("Sending GET /last-modified-by")
    resp = requests.get(API_ROOT + "last-modified-by")
    print("  Response [{}]: {}".format(resp.status_code, resp.text)) 
    assert 200 == resp.status_code
    assert CLIENT_ID == resp.text

# requires manual inspection to ensure the components match what is expected
def assert_get_state():
    print("Sending GET /state")
    resp = requests.get(API_ROOT + "state")
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    assert 200 == resp.status_code
    assert '"components"' in resp.text

def assert_post_display_on():
    print("Sending POST /display/on-off-state (on)")
    resp = requests.post(API_ROOT + "display/on-off-state", data="on", headers={CLIENT_HEADER: CLIENT_ID})
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    assert 204 == resp.status_code

def assert_post_display_off():
    print("Sending POST /display/on-off-state (off)")
    resp = requests.post(API_ROOT + "display/on-off-state", data="off", headers={CLIENT_HEADER: CLIENT_ID})
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    assert 204 == resp.status_code

def assert_flash_display(seconds):
    assert_post_display_on()
    sleep(seconds)
    assert_post_display_off()


def assert_post_state(state_json, is_valid=True):
    print("Sending POST /state")
    resp = requests.post(API_ROOT + "state", json=state_json, headers={CLIENT_HEADER: CLIENT_ID})
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    if is_valid:
        assert 204 == resp.status_code
    else:
        assert 400 == resp.status_code

def assert_reset_state():
    # reset as much as possible for new test case
    assert_post_display_off()
    assert_post_state(get_empty_state_json())
    assert_delete_all_files()

def assert_list_files() -> list:
    print("Sending GET /files")
    resp = requests.get(API_ROOT + "files")
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    assert 200 == resp.status_code
    return resp.json()["files"]

def assert_delete_all_files():
    print("Sending DELETE /files")
    resp = requests.delete(API_ROOT + "files", headers={CLIENT_HEADER: CLIENT_ID})
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    assert 204 == resp.status_code

def assert_put_file(target_file_name, file_data, is_animated, is_new_file, width=None, height=None):
    print("Sending PUT /files/" + target_file_name)
    resp = requests.put(
        API_ROOT + "files/" + target_file_name,
        data={
            "width": width,
            "height": height,
            "animated": "true" if is_animated else "false"
        },
        files={"file": file_data},
        headers={CLIENT_HEADER: CLIENT_ID}

    )
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    if is_new_file:
        assert 201 == resp.status_code
    else:
        assert 204 == resp.status_code

def assert_delete_file(target_file_name):
    print("Sending DELETE /files/" + target_file_name)
    resp = requests.delete(API_ROOT + "files/" + target_file_name, headers={CLIENT_HEADER: CLIENT_ID})
    print("  Response [{}]: {}".format(resp.status_code, resp.text))
    assert 204 == resp.status_code

def assert_get_frame_rate() -> dict:
    print("Sending GET /metrics/framerate")
    resp = requests.get(API_ROOT + "metrics/framerate")
    print("  Response [{}]: {}".format(resp.status_code, resp.text)) 
    assert 200 == resp.status_code
    as_json = resp.json()
    assert "renderer_frame_rate" in as_json
    return as_json

def assert_get_hw_params() -> dict:
    print("Sending GET /hw-params")
    resp = requests.get(API_ROOT + "hw-params")
    print("  Response [{}]: {}".format(resp.status_code, resp.text)) 
    assert 200 == resp.status_code
    as_json = resp.json()
    return as_json

def assert_post_hw_params(params: dict):
    print("Sending POST /hw-params : ", params)
    resp = requests.get(API_ROOT + "hw-params")
    resp = requests.post(API_ROOT + "hw-params", json=params, headers={CLIENT_HEADER: CLIENT_ID})
    print("  Response [{}]: {}".format(resp.status_code, resp.text)) 
    assert 204 == resp.status_code

#####################################################

test_cases : list[Callable]= []

# decorator to define a test case and add to list at same time
def testcase(func):
    test_cases.append(func)
    return func

@testcase
def test_get_info():
    assert_get_info()

@testcase
def test_display_on_off():
    assert_reset_state()
    assert_flash_display(2)

@testcase
def test_get_state():
    assert_reset_state()
    assert_get_state()

@testcase
def test_post_state_empty():
    assert_post_state(get_empty_state_json())

@testcase
def test_post_state_empty_and_get_last_client():
    assert_post_state(get_empty_state_json())
    assert_get_last_client()

@testcase
def test_post_state_line_and_get_state():
    assert_reset_state()
    json_state = {"components": [
        {
            "type": "line",
            "x1":  10,
            "y1": 10,
            "x2": 11,
            "y2": 5,
            "stroke_width": 1,
            "color": {"type": "static", "color": "#0022FF"}
        }
    ]}
    assert_post_state(json_state)
    assert_get_state()

@testcase
def test_post_state_line_and_clear_state_and_get_state():
    assert_reset_state()
    json_state = {"components": [
        {
            "type": "line",
            "x1":  10,
            "y1": 10,
            "x2": 11,
            "y2": 5,
            "stroke_width": 1,
            "color": {"type": "static", "color": "#0022FF"}
        }
    ]}
    assert_post_state(json_state)
    assert_post_state(get_empty_state_json())
    assert_get_state()

@testcase
def test_post_state_line_and_render():
    assert_reset_state()
    json_state = {"components": [
        {
            "type": "line",
            "x1":  10,
            "y1": 10,
            "x2": 11,
            "y2": 5,
            "stroke_width": 1,
            "color": {"type": "static", "color": "#0022FF"}
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2)

@testcase
def test_post_state_line_animated_color_and_render():
    assert_reset_state()
    json_state = {"components": [
        {
            "type": "line",
            "x1":  10,
            "y1": 30,
            "x2": 200,
            "y2": 35,
            "stroke_width": 20,
            "color": {
                "type": "animated",
                "duration": 60,
                "keyframes": [
                    [0, "#FF0000"],
                    [20, "rgb(0, 120, 0)"],
                    [90, "#00F"],
                    [100, "#FF0000"]
                ]
            }
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(4)


@testcase
def test_post_state_multiple_lines():
    assert_reset_state()
    json_state = {"components": [
        {
            "type": "line",
            "x1":  30,
            "y1": 10,
            "x2": 110,
            "y2": 10,
            "stroke_width": 5,
            "color": {"type": "static", "color": "#0022FF"}
        },
        {
            "type": "line",
            "x1":  20,
            "y1": 15,
            "x2": 100,
            "y2": 15,
            "stroke_width": 5,
            "color": {"type": "static", "color": "#FF0022"}
        },
        {
            "type": "line",
            "x1":  10,
            "y1": 20,
            "x2": 90,
            "y2": 20,
            "stroke_width": 5,
            "color": {"type": "static", "color": "#22FF00"}
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2)

@testcase
def test_post_state_multiple_lines_with_text():
    assert_reset_state()
    json_state = {"components": [
        {
            "type": "line",
            "x1":  30,
            "y1": 10,
            "x2": 110,
            "y2": 10,
            "stroke_width": 5,
            "color": {"type": "static", "color": "#0022FF"}
        },
        {
            "type": "line",
            "x1":  20,
            "y1": 15,
            "x2": 100,
            "y2": 15,
            "stroke_width": 5,
            "color": {"type": "static", "color": "#FF0022"}
        },
        {
            "type": "line",
            "x1":  10,
            "y1": 20,
            "x2": 90,
            "y2": 20,
            "stroke_width": 5,
            "color": {"type": "static", "color": "#22FF00"}
        },
        {
            "type": "text",
            "x":  100,
            "y": 40,
            "content": "Hello world",
            "font": "mono_default_7x13_italic",
            "color": {"type": "static", "color": "#44AA44"},
            "alignment": "Center"
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2)

@testcase
def test_post_clock_text():
    assert_reset_state()
    json_state = {"components": [
        {
            "type": "text",
            "x":  128,
            "y": 40,
            "content": "It's ${TIME %-I:%M:%S} and IU still sucks!",
            "font": "mono_default_5x7",
            "color": {"type": "static", "color": "#cfb991"},
            "alignment": "Center"
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(6)

@testcase
def test_post_state_every_font():
    assert_reset_state()
    assert_post_display_on() # Not gonna cycle it off/on for every font, that would take forever
    for font_name in assert_get_fonts():
        json_state = {"components": [
            {
                "type": "text",
                "x":  10,
                "y": 10,
                "content": font_name,
                "font": font_name,
                "color": {"type": "static", "color": "#44AA44"},
                "alignment": "Left"
            }
        ]}
        assert_post_state(json_state)
        sleep(0.2)

    assert_post_display_off()

@testcase
def test_upload_and_delete_file():
    with open(ROOT_DIR / "assets" / "test" / "vertical_gradient.png", "rb") as f:
        assert_put_file("smol_upload.png", ("dont_care_filename", f, "image/png"), False, True)
    assert_delete_file("smol_upload.png")

@testcase
def test_upload_files_and_get_files():
    assert_reset_state()
    with open(ROOT_DIR / "assets" / "test" / "vertical_gradient.png", "rb") as f:
        assert_put_file("smol_upload.png", ("dont_care_filename", f, "image/png"), False, True)
        f.seek(0)
        assert_put_file("smol_upload2.png", ("dont_care_filename", f, "image/png"), False, True)
    assert 2 == len(assert_list_files())

@testcase
def test_upload_files_and_delete_all_files():
    assert_reset_state()
    with open(ROOT_DIR / "assets" / "test" / "vertical_gradient.png", "rb") as f:
        assert_put_file("smol_upload.png", ("dont_care_filename", f, "image/png"), False, True)
        f.seek(0)
        assert_put_file("smol_upload2.png", ("dont_care_filename", f, "image/png"), False, True)
    assert 2 == len(assert_list_files())

    assert_delete_all_files()
    assert 0 == len(assert_list_files())

@testcase
def test_upload_files_and_modify_files():
    assert_reset_state()
    # Just check that the response code is correct for modification. Will need a test later on to
    # verify visually that the image updates upon reconfiguring the component state
    with open(ROOT_DIR / "assets" / "test" / "vertical_gradient.png", "rb") as f:
        assert_put_file("smol_upload.png", ("dont_care_filename", f, "image/png"), False, True)
        f.seek(0)
        assert_put_file("smol_upload.png", ("dont_care_filename", f, "image/png"), False, False)

@testcase
def test_draw_image():
    assert_reset_state()

    with open(ROOT_DIR / "assets" / "test" / "vertical_gradient.png", "rb") as f:
        assert_put_file("smol_upload.png", ("dont_care_filename", f, "image/png"), False, True)

    json_state = {"components": [
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "smol_upload.png"
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2)

@testcase
def test_draw_image_nonexistent_file():
    assert_reset_state()
    json_state = {"components": [
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "nonexistent.png"
        }
    ]}
    assert_post_state(json_state, False)
    assert_flash_display(1)

@testcase
def test_draw_animated_gif():
    assert_reset_state()

    with open(ROOT_DIR / "assets" / "test" / "gradient.gif", "rb") as f:
        assert_put_file("animated.gif", ("dont_care_filename", f, "image/gif"), True, True)

    json_state = {"components": [
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "animated.gif",
            "frame_slowdown": 8
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2.5)

@testcase
def test_draw_image_resize_maintain_aspect_ratio():
    assert_reset_state()

    with open(ROOT_DIR / "assets" / "test" / "vertical_gradient.png", "rb") as f:
        assert_put_file("smol_upload.png", ("dont_care_filename", f, "image/png"), False, True, None, 7)

    json_state = {"components": [
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "smol_upload.png"
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2)

@testcase
def test_draw_animated_resize_squish():
    assert_reset_state()

    with open(ROOT_DIR / "assets" / "test" / "gradient.gif", "rb") as f:
        assert_put_file("animated.gif", ("dont_care_filename", f, "image/gif"), True, True, 7, 10)

    json_state = {"components": [
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "animated.gif",
            "frame_slowdown": 8
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2.5)

@testcase
def test_post_state_rect_and_render():
    assert_reset_state()
    json_state = {"components": [
        {
          "type": "rectangle",
          "x": 30,
          "y": 20,
          "width": 20,
          "height": 10,
          "border_color": {
              "type": "animated",
              "duration": 60,
              "keyframes": [
                  [0, "#FF0000"],
                  [20, "0000FF"],
                  [90, "#00FFFF"],
                  [100, "#FF0000"]
              ]
          },
          "border_width": 3,
          "fill_color": {
              "type": "static",
              "color": "ffa09e"
          }
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2)


@testcase
def test_draw_animated_gif_scrolling():
    assert_reset_state()

    with open(ROOT_DIR / "assets" / "test" / "gradient.gif", "rb") as f:
        assert_put_file("animated.gif", ("dont_care_filename", f, "image/gif"), True, True)

    json_state = {"components": [
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "animated.gif",
            "frame_slowdown": 8,

            "motion_config": {
                "direction_degrees": 180,
                "distance_per_tick": 2,
                "periodicity": 270
            }
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(3)

@testcase
def test_draw_animated_gif_scrolling_diag():
    assert_reset_state()

    with open(ROOT_DIR / "assets" / "test" / "gradient.gif", "rb") as f:
        assert_put_file("animated.gif", ("dont_care_filename", f, "image/gif"), True, True)

    json_state = {"components": [
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "animated.gif",
            "frame_slowdown": 8,

            "motion_config": {
                "direction_degrees": 165,
                "distance_per_tick": 2,
                "periodicity": 30
            }
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2.5)

@testcase
def test_draw_animated_gif_scrolling_huge_period():
    assert_reset_state()

    with open(ROOT_DIR / "assets" / "test" / "gradient.gif", "rb") as f:
        assert_put_file("animated.gif", ("dont_care_filename", f, "image/gif"), True, True)

    json_state = {"components": [
        {
            "type": "image",
            "x":  -30,
            "y": -10,
            "source": "animated.gif",
            "frame_slowdown": 8,

            "motion_config": {
                "direction_degrees": 10,
                "distance_per_tick": 20,
                "periodicity": 310
            }
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(3)


@testcase
def test_draw_many_scrolling():
    assert_reset_state()

    with open(ROOT_DIR / "assets" / "test" / "gradient.gif", "rb") as f:
        assert_put_file("animated.gif", ("dont_care_filename", f, "image/gif"), True, True)

    json_state = {"components": [
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "animated.gif",
            "frame_slowdown": 8,

            "motion_config": {
                "direction_degrees": 270,
                "distance_per_tick": 3,
                "periodicity": 50
            }
        },
        {
            "type": "image",
            "x":  30,
            "y": 10,
            "source": "animated.gif",
            "frame_slowdown": 8,

            "motion_config": {
                "direction_degrees": 165,
                "distance_per_tick": 2,
                "periodicity": 30
            }
        },
        {
            "type": "rectangle",
            "x": 120,
            "y": 30,
            "width": 80,
            "height": 10,
            "border_color": {
                "type": "animated",
                "duration": 60,
                "keyframes": [
                    [0, "#FF0000"],
                    [20, "0000FF"],
                    [90, "#00FFFF"],
                    [100, "#FF0000"]
                ]
            },
            "border_width": 3,
            "motion_config": {
                "direction_degrees": 90,
                "distance_per_tick": 0.5,
                "periodicity": 10
            }
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(2.5)


@testcase
def test_plot_line():
    assert_reset_state()

    json_state = {"components": [
        {
            "type": "plot",
            "plot_config": {
                "type": "line",
                "line_stroke": 1,
                "line_color": {"type": "static", "color" :"#11ffff"} ,
                "x_spacing": 6,
                "fill_color": {"type": "static", "color": "#ff1111" }
            },
            "height": 30,
            "x": 20,
            "y": 20,
            "plot_y_axis_min": -13,
            "plot_y_axis_max": 13,
            "axis_color": {"type": "static", "color": "#ffffff"}, 
            "axis_stroke": 1,
            "data": [-10, 10, 8, 11, 2, 14, 15]
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(3)

@testcase
def test_plot_bar():
    assert_reset_state()

    json_state = {"components": [
        {
            "type": "plot",
            "plot_config": {
                "type": "bar",
                "column_width": 2,
                "fill_color": {"type": "static", "color": "#ff1111" }
            },
            "height": 30,
            "x": 2,
            "y": 10,
            "plot_y_axis_min": -13,
            "plot_y_axis_max": 13,
            "data": [-10, 10, 8, 11, 2, 14, 15, 10, 9]
        }
    ]}
    assert_post_state(json_state)
    assert_flash_display(3)

@testcase
def test_state_expiry():
    assert_reset_state()

    json_state = {
        "components": [
            {
                "type": "text",
                "x":  100,
                "y": 40,
                "content": "should disappear",
                "font": "mono_default_7x13_italic",
                "color": {"type": "static", "color": "#44AA44"},
                "alignment": "Center"
            }
        ],
        "expiration_sec": 2,
    }
    assert_post_state(json_state)
    assert_flash_display(4)

@testcase
def test_query_frame_rate():
    assert_reset_state()
    assert_post_display_on()
    sleep(0.3)
    assert_get_frame_rate()
    assert_post_display_off()
@testcase
def test_query_hw_params():
    assert_reset_state()
    assert_post_display_on()
    sleep(0.3)
    assert_get_hw_params()
    assert_post_display_off()

@testcase
def test_edit_hw_params():
    assert_reset_state()
    assert_post_display_on()
    sleep(0.3)
    orig_config = assert_get_hw_params()

    # since sim and real HW have different parameters, just pick one from sim to tweak for this test
    if "scaling_factor" not in orig_config:
        print("Evidently not running with sim... skipping rest of test case")

    config = copy.deepcopy(orig_config)
    config["scaling_factor"] = 2
    assert_post_hw_params(config)
    assert assert_get_hw_params() == config
    assert_post_display_off()
    # Now turn display on again and it should reflect the updated settings
    assert_flash_display(1)
    # now reset for next test case
    assert_post_hw_params(orig_config)


print("Starting...")
failures = 0
for test in test_cases:
    try:
        print()
        print("==================================")
        print("Running test", test.__name__)
        test()
    except requests.exceptions.ConnectionError as e:
        termcolor.cprint("Connection failed: " + str(e), "red")
        break
    except AssertionError as e:
        traceback.print_exception(e)
        termcolor.cprint("Failed assertion. Continuing...", "red")
        failures += 1

print("Total failures", failures)
