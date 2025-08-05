package com.gitlab.app

import com.gitlab.app.utils.*
import com.gitlab.app.models.Weather
import com.gitlab.app.api.WeatherApi
import java.util.ArrayList
import java.util.List as JavaList // type alias import
import kotlin.collections.List as KotlinList // fqn for disambiguation

// =================================================================
// Inheritance
// =================================================================

interface Clickable {
    fun onClick(source: View)
}

interface View {
    val id: String
}

open class BaseView(override val id: String) : View

class Button(id: String, val text: String): BaseView(id), Clickable {
    override fun onClick(source: View) {
        println("Button ${this.id} clicked by ${source.id}")
    }
}

class WeatherView : BaseView("weather-view") {
    fun getCurrent(): BaseView {
        return this
    }

    fun display(weather: Weather) {
        println("Weather is ${weather.description}")
    }
}

// =================================================================
// Generics
// =================================================================

interface DataProvider<T> {
    fun provide(): T
}

class StaticDataProvider<T>(private val data: T) : DataProvider<T> {
    override fun provide(): T = data
}

class ApiDataProvider<T>(private val api: WeatherApi, private val city: String) : DataProvider<T> where T: Weather {
    override fun provide(): T {
        return api.getWeather(city) as T
    }
}

// =================================================================
// Arguments and Function calls
// =================================================================

class Application {
    fun main(args: Array<String>) {
        log("Application has started") // From com.gitlab.app.utils

        val weatherView = WeatherView()
        val weatherApi = WeatherApi()

        val cities = args.split(",")

        for (city in cities) {
            val weather = weatherApi.getWeather(city)
            weatherView.display(weather)
        }
        // Inheritance usage
        val button = Button("my-button", "Click Me!")
        val clickable: Clickable = button
        val view = button as View
        clickable.onClick(view)

        // Generics usage
        val stringProvider = StaticDataProvider("hello world")
        println(stringProvider.provide())

        val weatherProvider = ApiDataProvider<Weather>(weatherApi, "london")
        val londonWeather: Weather = weatherProvider.provide()
        weatherView.display(londonWeather)

        // Arguments usage
        showWeather("paris", weatherApi, weatherView::display)

        // Generics with star projection
        val providers: KotlinList<DataProvider<*>> = listOf(stringProvider, weatherProvider)
        for (p in providers) {
            println(p.provide())
        }

        // Using aliased import
        val list: JavaList<String> = ArrayList()
        list.add("test")
    }

    fun showWeather(city: String, api: WeatherApi, displayer: (Weather) -> Unit) {
        val weather = api.getWeather(city)
        displayer(weather)
    }
}

private fun Array<String>.split(separator: String) = this.map { it.split(separator) }.flatten()

